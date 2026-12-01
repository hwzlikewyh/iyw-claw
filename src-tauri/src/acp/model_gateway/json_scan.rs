use std::io::{BufRead, BufReader, Read};
use std::ops::Range;

use super::{
    error::GatewayError,
    limits::{IO_BUFFER_BYTES, MAX_IMAGES, MAX_JSON_DEPTH},
};

const MAX_TOKEN_BYTES: usize = 1024;
const MAX_OBJECT_FIELDS: usize = 256;

#[derive(Clone, Copy)]
pub(super) enum ImageFormat {
    Responses,
    Chat,
    Messages,
    Edit,
}

pub(super) struct ImageSlot {
    pub file: Option<super::file_input::FileInput>,
    pub encoded: Range<u64>,
    pub replace: Range<u64>,
    pub mime: Option<String>,
    pub format: ImageFormat,
    pub source_extra: Vec<Range<u64>>,
    pub managed_id: Option<String>,
    pub rename: Option<Range<u64>>,
}

#[derive(Default)]
pub(super) struct Scan {
    pub model: String,
    pub operation: String,
    pub has_edit_sources: bool,
    pub edit_fields: Vec<(Range<u64>, &'static [u8])>,
    pub images: Vec<ImageSlot>,
}

#[derive(Default)]
pub(super) struct Value {
    pub span: Range<u64>,
    pub text: Option<String>,
    pub fields: Vec<(String, Value)>,
    pub inline: bool,
    pub https: bool,
    pub source_extra: Vec<Range<u64>>,
    pub key_span: Option<Range<u64>>,
}

pub(super) struct Parser {
    pub input: BufReader<Box<dyn Read + Send>>,
    pub offset: u64,
    result: Scan,
    editing: bool,
    normalize_edits: bool,
    prepare: bool,
}

pub(super) fn scan(reader: Box<dyn Read + Send>, path: &str) -> Result<Scan, GatewayError> {
    let mut parser = Parser {
        input: BufReader::with_capacity(IO_BUFFER_BYTES, reader),
        offset: 0,
        result: Scan::default(),
        editing: path.ends_with("/images/edits") || path.ends_with("/images/generations"),
        normalize_edits: path.ends_with("/images/edits"),
        prepare: path.ends_with("/images/input/prepare"),
    };
    parser.value(0, "root", true)?;
    parser.whitespace()?;
    if parser.peek()?.is_some() {
        return Err(GatewayError::input("Invalid JSON request"));
    }
    if path.ends_with("/images/edits") && !parser.result.has_edit_sources {
        return Err(GatewayError::input(
            "Image edits require at least one source image",
        ));
    }
    Ok(parser.result)
}

impl Parser {
    fn peek(&mut self) -> Result<Option<u8>, GatewayError> {
        Ok(self.input.fill_buf()?.first().copied())
    }

    pub(super) fn byte(&mut self) -> Result<u8, GatewayError> {
        let byte = self
            .peek()?
            .ok_or_else(|| GatewayError::input("Incomplete JSON request"))?;
        self.input.consume(1);
        self.offset += 1;
        Ok(byte)
    }

    fn whitespace(&mut self) -> Result<(), GatewayError> {
        while self.peek()?.is_some_and(|byte| byte.is_ascii_whitespace()) {
            self.byte()?;
        }
        Ok(())
    }

    fn value(&mut self, depth: usize, key: &str, active: bool) -> Result<Value, GatewayError> {
        if depth > MAX_JSON_DEPTH {
            return Err(GatewayError::input(
                "JSON nesting exceeds the gateway limit",
            ));
        }
        self.whitespace()?;
        match self.peek()? {
            Some(b'"') => self.string_value(key, active, depth),
            Some(b'{') => self.object(depth, key, active),
            Some(b'[') => self.array(depth, key, active),
            Some(_) => self.scalar(),
            None => Err(GatewayError::input("Empty JSON request")),
        }
    }

    fn string_value(&mut self, key: &str, active: bool, depth: usize) -> Result<Value, GatewayError> {
        let value = self.string()?;
        let scalar_image = self.editing && match key {
            "images" | "reference_images" => depth == 2,
            "image" | "image_url" | "mask" => depth == 1,
            _ => false,
        };
        if active {
            if let Some(slot) = super::json_image::string_slot(&value, key, scalar_image) {
                self.add_image(slot)?;
            }
        }
        Ok(value)
    }

    fn array(&mut self, depth: usize, key: &str, active: bool) -> Result<Value, GatewayError> {
        self.byte()?;
        self.whitespace()?;
        if self.peek()? == Some(b']') {
            self.byte()?;
            return Ok(Value::default());
        }
        loop {
            let item = self.value(depth + 1, key, active)?;
            if self.normalize_edits && depth == 1 && matches!(key, "images" | "reference_images") {
                self.result.record_edit_input(&item, false)?;
            }
            self.whitespace()?;
            match self.byte()? {
                b']' => break,
                b',' => {}
                _ => return Err(GatewayError::input("Invalid JSON array")),
            }
        }
        Ok(Value::default())
    }

    fn scalar(&mut self) -> Result<Value, GatewayError> {
        let mut bytes = Vec::new();
        while self
            .peek()?
            .is_some_and(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b',' | b']' | b'}'))
        {
            if bytes.len() == MAX_TOKEN_BYTES {
                return Err(GatewayError::input("JSON scalar is too large"));
            }
            bytes.push(self.byte()?);
        }
        serde_json::from_slice::<serde_json::Value>(&bytes)
            .map_err(|_| GatewayError::input("Invalid JSON scalar"))?;
        Ok(Value::default())
    }

    fn object(&mut self, depth: usize, parent: &str, active: bool) -> Result<Value, GatewayError> {
        let start = self.offset;
        let first_image = self.result.images.len();
        self.byte()?;
        let mut object = Value::default();
        let mut fields = 0;
        self.whitespace()?;
        if self.peek()? == Some(b'}') {
            self.byte()?;
            return Ok(object);
        }
        loop {
            self.field(&mut object, (depth, active, parent == "source"))?;
            fields += 1;
            if fields > MAX_OBJECT_FIELDS {
                return Err(GatewayError::input("Too many JSON image fields"));
            }
            self.whitespace()?;
            match self.byte()? {
                b'}' => break,
                b',' => {}
                _ => return Err(GatewayError::input("Invalid JSON object separator")),
            }
        }
        object.span = start..self.offset;
        self.record_object(&object, (depth, parent, active), first_image)?;
        let edit_item = self.editing
            && matches!(
                (depth, parent),
                (2, "images" | "reference_images") | (1, "mask" | "image" | "image_url")
            );
        if !edit_item && !matches!(parent, "source" | "image_url" | "input_audio" | "file") {
            object.fields.clear();
        }
        Ok(object)
    }

    fn record_object(
        &mut self,
        object: &Value,
        (depth, parent, active): (usize, &str, bool),
        first_image: usize,
    ) -> Result<(), GatewayError> {
        if matches!(object.text("type"), Some("tool_use" | "custom_tool_use")) {
            self.result.images.truncate(first_image);
        }
        if depth == 0 || parent == "response" && active {
            if let Some(model) = object.text("model") {
                self.result.model = model.to_owned();
            }
            self.result.operation = object.text("operation").unwrap_or_default().to_owned();
        }
        if active || self.prepare && depth == 0 {
            let editing = self.editing
                && matches!(
                    parent,
                    "images" | "mask" | "image" | "image_url" | "reference_images"
                );
            if let Some(slot) =
                super::json_image::slot(&object, editing, self.prepare && depth == 0)
            {
                self.add_image(slot)?;
            }
        }
        Ok(())
    }

    fn add_image(&mut self, slot: ImageSlot) -> Result<(), GatewayError> {
        let managed = slot.managed_id.is_some();
        let count = self
            .result
            .images
            .iter()
            .filter(|image| image.managed_id.is_some() == managed)
            .count();
        if count >= MAX_IMAGES && managed && !self.editing {
            return Ok(()); // 可选的历史 ID 优化超限时保留原文，不新增请求拒绝。
        }
        if count >= MAX_IMAGES {
            return Err(GatewayError::input("Too many request images"));
        }
        self.result.images.push(slot);
        Ok(())
    }

    fn field(
        &mut self,
        object: &mut Value,
        (depth, active, source): (usize, bool, bool),
    ) -> Result<(), GatewayError> {
        self.whitespace()?;
        let field_start = self.offset;
        if self.peek()? != Some(b'"') {
            return Err(GatewayError::input("Invalid JSON object key"));
        }
        let key = self
            .string()?
            .text
            .ok_or_else(|| GatewayError::input("JSON key exceeds limit"))?;
        let key_end = self.offset;
        self.whitespace()?;
        if self.byte()? != b':' {
            return Err(GatewayError::input("Invalid JSON object"));
        }
        let child_active = active && super::json_image::container(&key)
            || depth == 0
                && self.editing
                && matches!(
                    key.as_str(),
                    "images" | "mask" | "image" | "image_url" | "reference_images"
                );
        let mut value = self.value(depth + 1, &key, child_active)?;
        if self.normalize_edits
            && depth == 0
            && matches!(key.as_str(), "mask" | "image" | "image_url")
        {
            self.result.record_edit_input(&value, true)?;
        }
        value.key_span = Some(field_start..key_end);
        if source
            && !matches!(
                key.as_str(),
                "type" | "data" | "media_type" | "url" | "file_id"
            )
        {
            object.source_extra.push(field_start..self.offset);
        }
        if [
            "type",
            "mime_type",
            "media_type",
            "model",
            "operation",
            "data",
            "url",
            "image_url",
            "file_id",
            "file_data",
            "filename",
            "file",
            "input_audio",
            "format",
            "source",
        ]
        .contains(&key.as_str())
        {
            if object.get(&key).is_some() {
                return Err(GatewayError::input("Duplicate image metadata field"));
            }
            object.fields.push((key, value));
        }
        Ok(())
    }
}
