//! 受管 Responses 转 Gemini 时，只处理生成前明确拒绝的托管网页搜索。
use std::sync::OnceLock;

use codex_api::{ApiError, ResponsesApiRequest, TransportError};
use codex_tools::{ToolSpec, create_tools_raw_json_for_responses_api};
use http::StatusCode;

const SEARCH_REJECTION: &str =
    "Gemini Google Search cannot preserve source web-search access or execution constraints";

// 每回合至多恢复一次。只记失败的模型，不缓存工具内容或跨回合修改模型能力。
#[derive(Default)]
pub(super) struct SearchRecovery {
    rejected_model: OnceLock<String>,
}

impl SearchRecovery {
    pub(super) fn remember(&self, error: &ApiError, model: &str, tools: &[ToolSpec]) -> bool {
        if self.rejected_model.get().is_some() {
            return false;
        }
        let Some(reported) = rejected_index(error) else {
            return false;
        };
        let Some(index) = search_index(tools) else {
            return false;
        };
        // 中转可先将 namespace 展开为多个函数，错误下标未必是原始数组下标。
        let flattened: usize = tools[..index]
            .iter()
            .map(|tool| match tool {
                ToolSpec::Namespace(namespace) => namespace.tools.len(),
                _ => 1,
            })
            .sum();
        if reported != index && reported != flattened {
            return false;
        }
        if self.rejected_model.set(model.to_owned()).is_err() {
            return false;
        }
        tracing::warn!(
            tool_index = index,
            upstream_index = reported,
            live_search = unrestricted_live(&tools[index]),
            "managed gateway rejected Gemini web search controls; retrying once"
        );
        true
    }

    pub(super) fn apply(
        &self,
        request: &mut ResponsesApiRequest,
        tools: &[ToolSpec],
    ) -> serde_json::Result<()> {
        if self.rejected_model.get() != Some(&request.model) {
            return Ok(());
        }
        let Some(index) = search_index(tools) else {
            return Ok(());
        };
        let mut adjusted = tools.to_vec();
        // 仅实时搜索可等价省略默认 true。受限模式撤下可选工具，不能放宽为实时联网。
        if unrestricted_live(&adjusted[index]) {
            if let ToolSpec::WebSearch {
                external_web_access,
                ..
            } = &mut adjusted[index]
            {
                *external_web_access = None;
            }
        } else {
            adjusted.remove(index);
        }
        request.tools = Some(create_tools_raw_json_for_responses_api(&adjusted)?.into());
        Ok(())
    }
}

fn search_index(tools: &[ToolSpec]) -> Option<usize> {
    let mut indices = tools
        .iter()
        .enumerate()
        .filter_map(|(index, tool)| matches!(tool, ToolSpec::WebSearch { .. }).then_some(index));
    let index = indices.next()?;
    indices.next().is_none().then_some(index)
}

fn unrestricted_live(tool: &ToolSpec) -> bool {
    matches!(
        tool,
        ToolSpec::WebSearch {
            external_web_access: Some(true),
            indexed_web_access: None,
            filters: None,
            ..
        }
    )
}

fn rejected_index(error: &ApiError) -> Option<usize> {
    let ApiError::Transport(TransportError::Http {
        status: StatusCode::BAD_REQUEST,
        body: Some(body),
        ..
    }) = error
    else {
        return None;
    };
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let error = value.get("error")?;
    if error.get("code")?.as_str()? != "convert_request_failed"
        || error.get("type")?.as_str()? != "new_api_error"
    {
        return None;
    }
    let (index, reason) = error
        .get("message")?
        .as_str()?
        .strip_prefix("conversion would lose protocol semantics: tools[")?
        .split_once("]: ")?;
    let suffix = reason.strip_prefix(SEARCH_REJECTION)?;
    if !suffix.is_empty() && !(suffix.starts_with(" (request id: ") && suffix.ends_with(')')) {
        return None;
    }
    index.parse().ok()
}
