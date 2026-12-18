use std::io::Read;

use super::{
    error::GatewayError,
    json_scan::{Scan, Value},
    routing::ModelRoute,
    spool::Spool,
};

pub(super) fn retain_fields(depth: usize, parent: &str) -> bool {
    (depth == 1 && parent == "response")
        || matches!(parent, "source" | "image_url" | "input_audio" | "file")
}

impl Value {
    pub(super) fn record_field(
        &mut self,
        key: String,
        value: Self,
        (depth, source, span): (usize, bool, std::ops::Range<u64>),
    ) -> Result<(), GatewayError> {
        if source
            && !matches!(
                key.as_str(),
                "type" | "data" | "media_type" | "url" | "file_id"
            )
        {
            self.source_extra.push(span);
        }
        let keep = (depth == 0 && key == "response")
            || (depth <= 1 && MODEL_PARAMETERS.contains(&key.as_str()))
            || matches!(
                key.as_str(),
                "type"
                    | "mime_type"
                    | "media_type"
                    | "model"
                    | "operation"
                    | "data"
                    | "url"
                    | "image_url"
                    | "file_id"
                    | "file_data"
                    | "filename"
                    | "file"
                    | "input_audio"
                    | "format"
                    | "source"
            );
        if !keep {
            return Ok(());
        }
        if self.get(&key).is_some() {
            return Err(GatewayError::input("Duplicate request metadata field"));
        }
        self.fields.push((key, value));
        Ok(())
    }
}

const MODEL_PARAMETERS: &[&str] = &[
    "reasoning",
    "stream_options",
    "max_output_tokens",
    "max_tokens",
];

impl Scan {
    // 只接受请求根字段或 response.create 的直接 response，绝不遍历工具参数找模型。
    pub(super) fn record_model(&mut self, root: &Value) -> Result<(), GatewayError> {
        let nested = root
            .get("response")
            .filter(|_| root.text("type") == Some("response.create"))
            .filter(|response| response.get("model").is_some());
        if root.get("model").is_some() && nested.is_some() {
            return Err(GatewayError::input("Ambiguous model request"));
        }
        let request = nested.unwrap_or(root);
        if let Some(field) = request.get("model") {
            self.model = field.text.clone().unwrap_or_default();
            self.model_span = Some(field.span.clone());
            for key in MODEL_PARAMETERS {
                if let Some(value) = request.get(key).filter(|value| !value.span.is_empty()) {
                    self.model_parameters
                        .push(((*key).to_owned(), value.span.clone()));
                }
            }
        }
        Ok(())
    }

    pub(super) fn route_model(
        &mut self,
        route: &ModelRoute,
        body: &Spool,
    ) -> Result<Option<Spool>, GatewayError> {
        if self.model_span.is_some() && self.model.is_empty() {
            return Err(GatewayError::input("Invalid model field"));
        }
        // 保留 SDK 显式选择的辅助模型，控制帧没有 model 也直接通过。
        if self.model != route.native {
            return Ok(None);
        }
        let span = self
            .model_span
            .take()
            .ok_or_else(|| GatewayError::input("Missing model field boundary"))?;
        let replacement = serde_json::to_vec(&route.selected)
            .map_err(|_| GatewayError::input("Invalid model identifier"))?;
        self.model.clone_from(&route.selected);
        tracing::debug!(target: "model_gateway", phase = "model_routed",
            model = %route.selected, "applied session model");
        self.adjust_parameters(route, body)?;
        self.edit_fields.push((span, replacement));
        // 小请求在内存一次处理全部参数。附件和大包沿用现有的有界流式写入。
        if let Spool::Memory(bytes, _) = body {
            if self.images.is_empty() {
                return self.apply_memory(bytes).map(Some);
            }
        }
        Ok(None)
    }

    fn apply_memory(&mut self, bytes: &[u8]) -> Result<Spool, GatewayError> {
        self.edit_fields
            .sort_unstable_by_key(|(span, _)| span.start);
        let mut output = Vec::with_capacity(bytes.len());
        let mut offset = 0;
        for (span, replacement) in self.edit_fields.drain(..) {
            let prefix = bytes
                .get(offset..span.start as usize)
                .ok_or_else(|| GatewayError::input("Overlapping model parameters"))?;
            output.extend_from_slice(prefix);
            output.extend_from_slice(&replacement);
            offset = span.end as usize;
        }
        let tail = bytes
            .get(offset..)
            .ok_or_else(|| GatewayError::input("Invalid model parameter boundary"))?;
        output.extend_from_slice(tail);
        Spool::memory(output.into())
    }

    fn adjust_parameters(&mut self, route: &ModelRoute, body: &Spool) -> Result<(), GatewayError> {
        let Some(snapshot) = route.capabilities else {
            return Ok(());
        };
        for (key, span) in &self.model_parameters {
            let limit = snapshot.limits.max_output_tokens.filter(|count| *count > 0);
            let remove = match key.as_str() {
                "reasoning" if !snapshot.supports_reasoning_summary_parameter => Some("summary"),
                "stream_options" if !snapshot.supports_reasoning_summary_parameter => {
                    Some("reasoning_summary_delivery")
                }
                "max_output_tokens" | "max_tokens" if limit.is_some() => None,
                _ => continue,
            };
            let size = span.end - span.start;
            if size > super::limits::METADATA_BYTES as u64 {
                return Err(GatewayError::input(
                    "Model parameter exceeds the metadata limit",
                ));
            }
            let mut value: serde_json::Value =
                serde_json::from_reader(body.reader_at(span.start)?.take(size))
                    .map_err(|_| GatewayError::input("Invalid model parameter"))?;
            if let Some(field) = remove {
                if value
                    .as_object_mut()
                    .and_then(|map| map.remove(field))
                    .is_none()
                {
                    continue;
                }
            } else if let Some(maximum) =
                limit.filter(|max| value.as_u64().is_some_and(|n| n > *max))
            {
                value = maximum.into();
            } else {
                continue;
            }
            let bytes = serde_json::to_vec(&value)
                .map_err(|_| GatewayError::input("Invalid model parameter encoding"))?;
            self.edit_fields.push((span.clone(), bytes));
        }
        Ok(())
    }
}
