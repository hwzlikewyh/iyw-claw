use super::*;

fn page(api: &Service, id: i32, before: Option<usize>) -> Result<Value, String> {
    let mut data = api.history(id, (before, false))?;
    if data["history_stale"] == true {
        data = api.history(id, (before, true))?;
    }
    Ok(data)
}
pub(super) fn load(api: &Service, id: i32, all: bool) -> Result<Value, String> {
    let mut latest = page(api, id, None)?;
    if !all {
        return Ok(latest);
    }
    let mut pages = vec![latest["turns"].as_array().cloned().unwrap_or_default()];
    let mut before = latest["history_start"].as_u64().unwrap_or_default() as usize;
    while before > 0 {
        let next = page(api, id, Some(before))?;
        let cursor = next["history_start"].as_u64().unwrap_or_default() as usize;
        let turns = next["turns"].as_array().cloned().unwrap_or_default();
        if cursor >= before || turns.is_empty() {
            return Err("历史分页没有前进，请重试".into());
        }
        if next["history_total_turns"] != latest["history_total_turns"]
            || next["transcript_watermark"] != latest["transcript_watermark"]
        {
            return Err("读取期间会话内容发生变化，请重试".into());
        }
        pages.push(turns);
        before = cursor;
    }
    latest["turns"] = json!(pages.into_iter().rev().flatten().collect::<Vec<_>>());
    latest["history_start"] = json!(0);
    Ok(latest)
}
pub(super) fn turn_text(turn: &Value) -> String {
    turn["blocks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|block| {
            let value = |key| block[key].as_str().unwrap_or("");
            match value("type") {
                "text" | "thinking" => value("text").to_owned(),
                "tool_use" => format!("{}\n{}", value("tool_name"), value("input_preview")),
                "tool_result" => value("output_preview").to_owned(),
                "display_image" => block["caption"].as_str().unwrap_or(value("name")).into(),
                "image_generation" => value("revised_prompt").into(),
                _ => String::new(),
            }
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}
fn block_markdown(block: &Value) -> String {
    let value = |key| block[key].as_str().unwrap_or("");
    match value("type") {
        "text" => value("text").into(),
        "thinking" => value("text")
            .lines()
            .map(|s| format!("> {s}"))
            .collect::<Vec<_>>()
            .join("\n"),
        "tool_use" => format!("> **{}**\n\n{}", value("tool_name"), value("input_preview")),
        "tool_result" => format!(
            "> {}\n\n{}",
            if block["is_error"] == true {
                "工具错误"
            } else {
                "工具结果"
            },
            value("output_preview")
        ),
        "image" => image_markdown(block),
        "image_generation" => format!(
            "{}\n\n{}",
            value("revised_prompt"),
            image_markdown(&block["image"])
        ),
        "display_image" => format!("[图片：{}] {}", value("name"), value("caption")),
        _ => String::new(),
    }
}
fn image_markdown(image: &Value) -> String {
    let mime = image["mime_type"].as_str().unwrap_or("");
    let data = image["data"].as_str().unwrap_or("");
    if !matches!(
        mime,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif" | "image/bmp"
    ) || data.is_empty()
    {
        return String::new();
    }
    if !data
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'\r' | b'\n'))
    {
        return String::new();
    }
    format!("![图片](data:{mime};base64,{data})")
}
pub(super) fn export(detail: &Value, html: bool) -> String {
    let summary = &detail["summary"];
    let title = summary["title"].as_str().unwrap_or("未命名会话");
    let agent = crate::session_manager::builtin_name(summary["agent_type"].as_str().unwrap_or(""))
        .unwrap_or("智能体");
    let mut output = format!("# {title}\n\n智能体：{agent}\n\n");
    for turn in detail["turns"].as_array().into_iter().flatten() {
        let role = match turn["role"].as_str() {
            Some("user") => "用户",
            Some("assistant") => "助手",
            _ => "系统",
        };
        output.push_str(&format!("## {role}\n\n"));
        for block in turn["blocks"].as_array().into_iter().flatten() {
            let content = block_markdown(block);
            if !content.is_empty() {
                output.push_str(&content);
                output.push_str("\n\n");
            }
        }
    }
    if !html {
        return output;
    }
    let body = markdown::to_html(&output);
    format!("<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>会话导出</title><style>body{{font-family:sans-serif;max-width:900px;margin:40px auto;padding:0 24px;line-height:1.7}}img{{max-width:100%}}pre{{overflow:auto}}blockquote{{border-left:3px solid #ddd;padding-left:16px}}</style><body>{body}</body></html>")
}
