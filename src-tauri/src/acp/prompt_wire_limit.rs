use std::io::{self, Write};

use sacp::schema::PromptRequest;
use serde::Serialize;

use crate::models::AgentType;

// claude-agent-acp 0.108.0 使用 SDK 2.7.0 的单条 NDJSON 上限。
const CLAUDE_MESSAGE_MAX_BYTES: usize = 32 * 1024 * 1024;
const JSON_RPC_ENVELOPE_BYTES: usize = 1024;

struct ByteCounter(usize);

impl Write for ByteCounter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn validate(agent: AgentType, request: &PromptRequest) -> Result<(), String> {
    if agent != AgentType::ClaudeCode {
        return Ok(());
    }
    validate_size(request)
}

fn validate_size(request: &impl Serialize) -> Result<(), String> {
    // 计数实际 JSON（含转义和上下文），不额外分配一份大图消息。
    let mut counter = ByteCounter(JSON_RPC_ENVELOPE_BYTES);
    serde_json::to_writer(&mut counter, request)
        .map_err(|_| "无法编码远山请求，请检查输入后重试。".to_owned())?;
    if counter.0 <= CLAUDE_MESSAGE_MAX_BYTES {
        return Ok(());
    }
    tracing::warn!(
        request_bytes = counter.0,
        limit_bytes = CLAUDE_MESSAGE_MAX_BYTES,
        "[ACP] rejected oversized 远山 prompt before transport write"
    );
    Err(
        "远山请求超过 32 MiB 传输上限，尚未发送。请重新上传图片以使用 URL，或减少附件后重试。"
            .into(),
    )
}
