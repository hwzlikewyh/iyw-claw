use super::file_upload::FileDescriptor;
use super::media_string::JsonStringReader;
use super::{
    error::GatewayError,
    json_scan::{ImageFormat, ImageSlot, Value},
    spool::Spool,
};
use base64::{engine::general_purpose::STANDARD, read::DecoderReader};
use std::io::{BufRead, BufReader, Read};

pub(super) struct FileInput {
    pub filename: String,
    pub text_type: &'static str,
}

pub(super) fn slot(object: &Value) -> Option<ImageSlot> {
    let kind = object.text("type")?;
    let (source, value, media) = file_value(object, kind)?;
    if value.span.end < value.span.start + 2 {
        return None;
    }
    let filename = source
        .text("filename")
        .unwrap_or_else(|| {
            if media == Some("audio/wav") {
                "audio.wav"
            } else if media == Some("audio/mpeg") {
                "audio.mp3"
            } else {
                "attachment.bin"
            }
        })
        .to_owned();
    Some(ImageSlot {
        encoded: value.span.clone(),
        replace: object.span.clone(),
        mime: media.map(str::to_owned),
        format: ImageFormat::Responses,
        source_extra: Vec::new(),
        managed_id: None,
        rename: None,
        file: Some(FileInput {
            filename,
            text_type: if kind == "input_file" {
                "input_text"
            } else {
                "text"
            },
        }),
    })
}

fn file_value<'a>(
    object: &'a Value,
    kind: &str,
) -> Option<(&'a Value, &'a Value, Option<&'a str>)> {
    let fields = match kind {
        "input_file" => (object, object.get("file_data")?, object.text("mime_type")),
        "file" => {
            let source = object.get("file").unwrap_or(object);
            (source, source.get("file_data")?, source.text("mime_type"))
        }
        "document" => {
            let source = object.get("source")?;
            if source.text("type") != Some("base64") {
                return None;
            }
            (source, source.get("data")?, source.text("media_type"))
        }
        "input_audio" => {
            let source = object.get("input_audio")?;
            let mime = match source.text("format")? {
                "wav" => "audio/wav",
                "mp3" => "audio/mpeg",
                _ => return None,
            };
            (source, source.get("data")?, Some(mime))
        }
        _ => return None,
    };
    Some(fields)
}

pub(super) fn decode(
    body: &Spool,
    slot: &ImageSlot,
) -> Result<(FileDescriptor, std::fs::File), GatewayError> {
    let input = slot
        .file
        .as_ref()
        .ok_or_else(|| GatewayError::input("Missing file descriptor"))?;
    let source = body
        .reader_at(slot.encoded.start + 1)?
        .take(slot.encoded.end - slot.encoded.start - 2);
    let mut reader =
        BufReader::with_capacity(super::limits::IO_BUFFER_BYTES, JsonStringReader(source));
    let mime = read_mime(&mut reader, slot.mime.as_deref())?;
    let (filename, mime) = file_metadata(&input.filename, &mime);
    let (file, digest, size) = super::file_upload::snapshot(DecoderReader::new(reader, &STANDARD))?;
    Ok((
        FileDescriptor {
            filename,
            mime_type: mime,
            sha256: digest,
            size_bytes: size,
        },
        file,
    ))
}

fn file_metadata(filename: &str, mime: &str) -> (String, String) {
    const FORMATS: &[(&str, &str)] = &[
        ("pdf", "application/pdf"),
        ("doc", "application/msword"),
        (
            "docx",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ),
        (
            "xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (
            "pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        ("wav", "audio/wav"),
        ("mp3", "audio/mpeg"),
        ("txt", "text/plain"),
    ];
    let mut name = filename.to_owned();
    let mut media = mime.to_owned();
    if filename == "attachment.bin" {
        if let Some((ext, _)) = FORMATS.iter().find(|(_, kind)| *kind == mime) {
            name = format!("attachment.{ext}");
        }
    } else if mime == "application/octet-stream" {
        let extension = filename
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if let Some((_, kind)) = FORMATS.iter().find(|(ext, _)| *ext == extension) {
            media = (*kind).to_owned();
        }
    }
    (name, media)
}

fn read_mime(reader: &mut impl BufRead, declared: Option<&str>) -> Result<String, GatewayError> {
    let prefix = reader.fill_buf()?;
    let mut mime = declared
        .map(str::to_owned)
        .unwrap_or_else(|| "application/octet-stream".into());
    if prefix.starts_with(b"data:") {
        let end = prefix
            .iter()
            .position(|byte| *byte == b',')
            .filter(|end| *end < 256)
            .ok_or_else(|| GatewayError::input("Invalid file data URL"))?;
        if !prefix[..end].ends_with(b";base64") {
            return Err(GatewayError::input("File data URL must use Base64"));
        }
        let actual = std::str::from_utf8(&prefix[5..end - 7])
            .map_err(|_| GatewayError::input("Invalid file MIME"))?;
        if declared.is_some_and(|mime| mime != actual) {
            return Err(GatewayError::input("Conflicting file MIME types"));
        }
        mime = actual.to_owned();
        reader.consume(end + 1);
    }
    Ok(mime)
}
