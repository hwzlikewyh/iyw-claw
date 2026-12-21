use super::{parse_tool_call_output_text, ToolCallOutput, ToolCallState, ToolCallStatus};

const MAX_OUTPUT_BYTES: usize = 256 * 1024;

pub(super) fn is_native(meta: Option<&serde_json::Value>) -> bool {
    meta.and_then(|meta| meta.pointer("/iyw/rawOutputAppend"))
        .and_then(serde_json::Value::as_bool)
        .is_some()
}

pub(super) fn is_compaction_summary(meta: Option<&serde_json::Value>) -> bool {
    meta.and_then(|meta| meta.get(crate::parsers::compaction::SUMMARY_META_KEY))
        .and_then(serde_json::Value::as_bool)
        == Some(true)
}

/// 摘要是保留上下文的文本；流式分片和 JSON 外形的摘要都不能被重新解析。
pub(super) fn apply_summary(tool: &mut ToolCallState, text: Option<&str>, append: bool) {
    let Some(text) = text else {
        return;
    };
    append_text(tool, text, append);
}

pub(super) fn apply(tool: &mut ToolCallState, text: Option<&str>, append: bool) {
    let Some(text) = text else {
        return;
    };
    if !append
        && matches!(
            tool.status,
            ToolCallStatus::Completed | ToolCallStatus::Failed
        )
    {
        tool.output = Some(parse_tool_call_output_text(text));
        return;
    }
    append_text(tool, text, append);
}

fn append_text(tool: &mut ToolCallState, text: &str, append: bool) {
    // 原始文本原地追加，避免每个增量替换快照，也不提前解析未完成的 JSON。
    if !append || !matches!(tool.output, Some(ToolCallOutput::Text { .. })) {
        tool.output = Some(ToolCallOutput::Text {
            content: String::new(),
        });
    }
    if let Some(ToolCallOutput::Text { content }) = &mut tool.output {
        // 超大分片只留可显示的 UTF-8 后缀，不先把几 MiB 输出分配到常驻缓冲区。
        if text.len() >= MAX_OUTPUT_BYTES {
            let start = boundary(text, text.len() - MAX_OUTPUT_BYTES);
            *content = text[start..].to_owned();
            return;
        }
        let excess = (content.len() + text.len()).saturating_sub(MAX_OUTPUT_BYTES);
        if excess > 0 {
            content.drain(..boundary(content, excess));
        }
        content.push_str(text);
    }
}

/// 保持单片优先的解析顺序。已完整的对象、数组等不能再追加 JSON 字符，释放原始副本。
pub(super) fn update_input(tool: &mut ToolCallState, chunk: &str) {
    let parsed = serde_json::from_str::<serde_json::Value>(chunk).ok();
    if tool.raw_input_chunks.is_empty() && parsed.as_ref().is_some_and(|v| !v.is_number()) {
        tool.input = parsed;
        return;
    }
    if tool.raw_input_chunks.is_empty() {
        tool.raw_input_chunks.push(String::new());
    }
    let buffer = &mut tool.raw_input_chunks[0];
    buffer.push_str(chunk);
    if let Some(value) = parsed {
        // 单片也可能只是对象中的数字或字符串。前缀仍可补全时要留给迟到的分片。
        let replaced = buffer.len() > chunk.len()
            && !value.is_number()
            && serde_json::from_str::<serde::de::IgnoredAny>(buffer).is_err_and(|e| !e.is_eof());
        tool.input = Some(value);
        if replaced {
            tool.raw_input_chunks = Vec::new();
        }
    } else if let Ok(value) = serde_json::from_str::<serde_json::Value>(buffer) {
        let complete = !value.is_number();
        tool.input = Some(value);
        if complete {
            tool.raw_input_chunks = Vec::new();
        }
    }
}

pub(super) fn snapshot_call(call: &ToolCallState) -> ToolCallState {
    ToolCallState {
        id: call.id.clone(),
        kind: call.kind.clone(),
        label: call.label.clone(),
        status: call.status.clone(),
        input: call.input.clone(),
        output: call.output.clone(),
        content: call.content.clone(),
        locations: call.locations.clone(),
        meta: call.meta.clone(),
        images: call.images.clone(),
        raw_input_chunks: Vec::new(),
        started_at: call.started_at,
    }
}

fn boundary(text: &str, mut offset: usize) -> usize {
    while !text.is_char_boundary(offset) {
        offset += 1;
    }
    offset
}

pub(super) fn compact_finished(tool: &mut ToolCallState) {
    const MIN_SLACK: usize = 32 * 1024;
    if !matches!(tool.status, ToolCallStatus::Completed | ToolCallStatus::Failed) {
        return;
    }
    // 完整输入已在解析时回收。工具状态可能提前到达，保留尚未拼完的输入。
    let Some(ToolCallOutput::Text { content }) = tool.output.as_mut() else {
        return;
    };
    if content.capacity().saturating_sub(content.len()) >= MIN_SLACK {
        content.shrink_to_fit();
    }
}
