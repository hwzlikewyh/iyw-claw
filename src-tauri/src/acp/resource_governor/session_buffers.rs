use super::SessionState;
use crate::acp::{
    session_state::{LiveContentBlock, ToolCallOutput, ToolCallState},
    types::{PromptInputBlock, SessionConfigKindInfo, SessionConfigSelectOptionInfo, UserMessageBlock},
};
use serde::Serialize;
use serde_json::Value;
use std::mem::size_of;

/// 仅统计可归属的会话缓冲。共享运行时、任务栈、模型内部和分配器开销不在此列。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionBuffers {
    pub message_bytes: usize,
    pub tool_bytes: usize,
    pub input_bytes: usize,
    pub config_bytes: usize,
    pub replay_bytes: usize,
    pub replay_events: usize,
    pub tool_calls: usize,
    pub queued_inputs: usize,
    pub context_used: Option<u64>,
    pub context_limit: Option<u64>,
}

impl SessionBuffers {
    pub(crate) fn measure(state: &SessionState) -> Self {
        let (replay_events, replay_bytes) = state.recent_events.usage();
        Self {
            message_bytes: messages(state),
            tool_bytes: state
                .active_tool_calls
                .iter()
                .map(|(key, call)| key.capacity() + tool(call))
                .sum(),
            input_bytes: inputs(state),
            config_bytes: configuration(state),
            replay_bytes,
            replay_events,
            tool_calls: state.active_tool_calls.len(),
            queued_inputs: state
                .agent_inputs
                .iter()
                .filter(|item| !item.is_terminal())
                .count(),
            context_used: state.usage.as_ref().map(|u| u.used),
            context_limit: state.usage.as_ref().map(|u| u.size),
        }
    }
}

fn optional(value: &Option<String>) -> usize {
    value.as_ref().map_or(0, String::capacity)
}

// 在持有会话读锁时只访问容量和容器元数据，不序列化、复制或扫描正文与图片。
fn json_bytes(value: &Value) -> usize {
    match value {
        Value::String(text) => text.capacity(),
        Value::Array(items) => {
            items.capacity() * size_of::<Value>() + items.iter().map(json_bytes).sum::<usize>()
        }
        Value::Object(fields) => {
            fields.len() * size_of::<(String, Value)>()
                + fields
                    .iter()
                    .map(|(k, v)| k.capacity() + json_bytes(v))
                    .sum::<usize>()
        }
        _ => 0,
    }
}

fn tool(call: &ToolCallState) -> usize {
    let output = match &call.output {
        Some(ToolCallOutput::Text { content }) => content.capacity(),
        Some(ToolCallOutput::Error { message }) => message.capacity(),
        Some(ToolCallOutput::Json { value }) => json_bytes(value),
        None => 0,
    };
    let images = call
        .images
        .iter()
        .map(|image| image.data.capacity() + image.mime_type.capacity() + optional(&image.uri))
        .sum::<usize>();
    let metadata = [&call.input, &call.locations, &call.meta]
        .into_iter()
        .filter_map(Option::as_ref)
        .map(json_bytes)
        .sum::<usize>();
    output
        + images
        + metadata
        + call.id.capacity()
        + call.label.capacity()
        + optional(&call.content)
        + call.raw_input_chunks.iter().map(String::capacity).sum::<usize>()
}

fn messages(state: &SessionState) -> usize {
    let live = state.live_message.as_ref().map_or(0, |message| {
        message
            .content
            .iter()
            .map(|block| match block {
                LiveContentBlock::Text { text } | LiveContentBlock::Thinking { text } => text.capacity(),
                LiveContentBlock::ToolCallRef { tool_call_id } => tool_call_id.capacity(),
                LiveContentBlock::Plan { entries } => json_bytes(entries),
                LiveContentBlock::UserInput {
                    message_id, blocks, ..
                } => message_id.capacity() + user_blocks(blocks),
            })
            .sum::<usize>()
    });
    let pages = state
        .interactive_html
        .iter()
        .map(|p| p.title.capacity() + p.html.capacity() + optional(&p.url))
        .sum::<usize>();
    live + pages + optional(&state.last_assistant_text)
}

fn user_blocks(blocks: &[UserMessageBlock]) -> usize {
    blocks
        .iter()
        .map(|block| match block {
            UserMessageBlock::Text { text } => text.capacity(),
            UserMessageBlock::Image { data, mime_type, uri } => {
                data.capacity() + mime_type.capacity() + optional(uri)
            }
        })
        .sum()
}

fn prompt_block(block: &PromptInputBlock) -> usize {
    match block {
        PromptInputBlock::Text { text } => text.capacity(),
        PromptInputBlock::Image {
            data,
            mime_type,
            uri,
            local_path,
        } => data.capacity() + mime_type.capacity() + optional(uri) + optional(local_path),
        PromptInputBlock::Resource {
            uri,
            mime_type,
            text,
            blob,
        } => uri.capacity() + optional(mime_type) + optional(text) + optional(blob),
        PromptInputBlock::ResourceLink {
            uri,
            name,
            mime_type,
            description,
        } => uri.capacity() + name.capacity() + optional(mime_type) + optional(description),
    }
}

fn inputs(state: &SessionState) -> usize {
    let pending = state
        .pending_user_message
        .as_ref()
        .map_or(0, |p| user_blocks(&p.blocks));
    let feedback = state
        .feedback
        .iter()
        .map(|item| item.text.capacity())
        .sum::<usize>();
    let queue = state
        .agent_inputs
        .iter()
        .map(|item| {
            item.payload.display_text.capacity() + item.payload.blocks.iter().map(prompt_block).sum::<usize>()
        })
        .sum::<usize>();
    pending + feedback + queue
}

fn options(values: &[SessionConfigSelectOptionInfo]) -> usize {
    values
        .iter()
        .map(|v| v.value.capacity() + v.name.capacity() + optional(&v.description))
        .sum()
}

fn configuration(state: &SessionState) -> usize {
    let settings = state
        .config_options
        .iter()
        .flatten()
        .map(|item| {
            let SessionConfigKindInfo::Select(choice) = &item.kind;
            let groups = choice
                .groups
                .iter()
                .map(|g| g.group.capacity() + g.name.capacity() + options(&g.options))
                .sum::<usize>();
            item.id.capacity()
                + item.name.capacity()
                + optional(&item.description)
                + choice.current_value.capacity()
                + options(&choice.options)
                + groups
        })
        .sum::<usize>();
    let commands = state
        .available_commands
        .iter()
        .map(|c| c.name.capacity() + c.description.capacity() + optional(&c.input_hint))
        .sum::<usize>();
    settings
        + commands
        + state
            .user_memory_context
            .documents
            .values()
            .map(String::capacity)
            .sum::<usize>()
}
