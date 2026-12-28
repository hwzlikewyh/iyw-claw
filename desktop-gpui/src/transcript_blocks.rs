use super::*;

impl Block {
    pub(super) fn read(block: &Value, source: &str, index: usize) -> Option<Self> {
        let value = |key: &str| block[key].as_str().unwrap_or("");
        let id = block["tool_use_id"].as_str().filter(|id| !id.is_empty());
        let index_key = |kind| format!("{kind}:{source}:{index}");
        match value("type") {
            "text" if !value("text").trim().is_empty() => Some(Self::Text(value("text").to_owned().into())),
            "gpui_pending_image" => Some(Self::Image(crate::message_image::Picture::attachment(
                PathBuf::from(value("local_path")),
                value("name").to_owned(),
                value("mime_type").to_owned(),
            ))),
            "image" | "image_generation" => Some(Self::Image(Picture::read(block))),
            "resource_link" if !value("uri").is_empty() => {
                Some(Self::Resource(crate::history_references::resources::Resource {
                    name: value("name").to_owned(),
                    uri: value("uri").to_owned(),
                }))
            }
            "thinking" if !value("text").trim().is_empty() => {
                Some(Self::Step(Step::new(index_key("thinking"), "思考", value("text"), "")))
            }
            "tool_use" => Some(Self::Step(Step::tool(
                id.map(|s| format!("tool:{s}")).unwrap_or_else(|| index_key("call")),
                (
                    block["tool_name"].as_str().unwrap_or("调用工具"),
                    &serde_json::from_str(value("input_preview"))
                        .unwrap_or_else(|_| Value::String(value("input_preview").into())),
                    &block["meta"],
                ),
                "completed",
            ))),
            "tool_result" => {
                let images = Picture::tool_result(block);
                // 图像结果由 Picture 展示，不再为不会挂载的步骤复制一份完整输出。
                let detail = if images.is_empty() { value("output_preview") } else { "" };
                let status = if block["is_error"] == true { "failed" } else { "completed" };
                Some(Self::Result {
                    images,
                    id: id.map(|s| format!("tool:{s}")),
                    step: Step::new(index_key("result"), "工具结果", detail, status),
                })
            }
            _ => None,
        }
    }
}
