use std::sync::atomic::Ordering;

use crate::acp::session_state::{LiveContentBlock, LiveMessage, SessionState, ToolCallStatus};
use crate::acp::types::PlanEntryInfo;

mod channel_reply;
mod scheduled_task;

pub(crate) const AUTO_CONTINUATION_PROMPT: &str =
    "继续完成当前用户请求。不要复述计划；执行尚未完成且已获授权的步骤。\n如果需要新的用户授权、选择或信息，明确说明阻塞并停止。";

pub(crate) const INTERRUPTED_CONTINUATION_PROMPT: &str =
    "上一轮因输出预算中断。先检查最近工具调用结果和工作区状态，不要重复已经成功的操作；从未完成的位置继续。大文件或补丁拆成多个小操作，每次完成后再继续。";

const MAX_OUTPUT_BUDGET_CONTINUATIONS: u8 = 3;

pub(crate) const EMPTY_CHANNEL_CONTINUATION_PROMPT: &str =
    "上一回合没有生成可发送的回复。先检查最近工具结果和会话状态，不要重复已经成功的操作；继续完成当前已获授权的用户请求，并给出明确回复。需要新的授权、选择或信息时，说明阻塞并停止。";

pub(crate) const SCHEDULED_TASK_CONTINUATION_PROMPT: &str =
    "用户明确要求创建真实的 iyw-claw 定时任务，但上一轮没有已验证的创建收据。不要把 CSV、文档或文字承诺当作创建成功。检查时间、时区、项目、执行 Agent 和任务内容；缺少会改变执行结果的选项时只询问缺项，否则调用 create_scheduled_task，确认返回 status=verified、verified=true 和任务 ID，并回读核验任务。";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AutoContinuationEvidence {
    pub reason_code: &'static str,
    pub evidence_kind: &'static str,
    /// Only structured plan evidence may trigger an automatic prompt. Text
    /// promises are surfaced as recoverable user action instead.
    pub auto_run: bool,
}

pub(crate) fn evaluate(
    state: &SessionState,
    stop_reason: &str,
    had_output: bool,
) -> Option<AutoContinuationEvidence> {
    if let Some(evidence) = channel_reply::evaluate(state, stop_reason) {
        return Some(evidence);
    }
    if stop_reason != "end_turn" || !had_output || !is_direct_user_session(state) {
        return None;
    }
    if has_blocking_work(state) {
        return None;
    }
    let Some(live) = state.live_message.as_ref() else {
        return None;
    };
    let text = assistant_text_after_last_tool(live);
    if is_explicit_blocker_or_question(&text) {
        return None;
    }
    if scheduled_task::create_was_requested(state) && !scheduled_task::has_verified_create(state) {
        return Some(AutoContinuationEvidence {
            reason_code: "scheduled_task_create_missing_receipt",
            evidence_kind: "scheduled_task_create",
            auto_run: true,
        });
    }
    if is_explicit_completion(&text) || mentions_sensitive_action(&text) {
        return None;
    }
    if has_pending_plan(live) {
        return Some(AutoContinuationEvidence {
            reason_code: "plan_pending",
            evidence_kind: "plan",
            auto_run: true,
        });
    }
    is_action_promise(&text).then_some(AutoContinuationEvidence {
        reason_code: "action_promise_without_tool",
        evidence_kind: "commitment_text",
        auto_run: true,
    })
}

pub(crate) fn evaluate_interrupted(
    state: &SessionState,
    reason_code: &'static str,
    had_output: bool,
) -> Option<AutoContinuationEvidence> {
    if !had_output
        || !is_direct_user_session(state)
        || has_blocking_work(state)
        || next_attempt(state, "budget").is_none()
    {
        return None;
    }
    Some(AutoContinuationEvidence {
        reason_code,
        evidence_kind: "budget",
        auto_run: true,
    })
}

pub(crate) fn next_attempt(state: &SessionState, evidence_kind: &str) -> Option<u8> {
    if !state.turn_in_flight || has_blocking_work(state) {
        return None;
    }
    let previous = state
        .auto_continuation
        .as_ref()
        .filter(|info| info.source_generation == state.turn_generation);
    let Some(previous) = previous else {
        return Some(1);
    };
    (evidence_kind == "budget"
        && matches!(previous.phase.as_str(), "started" | "in_flight")
        && previous.attempt < MAX_OUTPUT_BUDGET_CONTINUATIONS)
        .then(|| previous.attempt.saturating_add(1))
}

fn is_direct_user_session(state: &SessionState) -> bool {
    let owner = state.owner_window_label.as_str();
    state.conversation_id.is_some()
        && !state.is_delegation_child
        && !owner.starts_with("chat_channel:")
        && owner != "automation"
        && owner != "web"
        && !owner.starts_with("automation:")
        && !owner.starts_with("delegation:")
        && owner != "delegation-probe"
}

fn has_blocking_work(state: &SessionState) -> bool {
    state.turn_completion_pending
        || state.pending_permission.is_some()
        || state.pending_question.is_some()
        || state.pending_channel_confirmation.is_some()
        || !state.active_delegations.is_empty()
        || state.agent_inputs.iter().any(|item| !item.is_terminal())
        || state.active_terminal_count.load(Ordering::Acquire) > 0
        || state.has_active_background_work(chrono::Utc::now())
        || state.active_tool_calls.values().any(|tool| {
            matches!(
                tool.status,
                ToolCallStatus::Pending | ToolCallStatus::InProgress
            )
        })
}

fn assistant_text_after_last_tool(live: &LiveMessage) -> String {
    let start = live
        .content
        .iter()
        .rposition(|block| matches!(block, LiveContentBlock::ToolCallRef { .. }))
        .map(|index| index + 1)
        .unwrap_or(0);
    live.content[start..]
        .iter()
        .filter_map(|block| match block {
            LiveContentBlock::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
        .trim()
        .to_string()
}

fn latest_plan(live: &LiveMessage) -> Option<Vec<PlanEntryInfo>> {
    live.content.iter().rev().find_map(|block| match block {
        LiveContentBlock::Plan { entries } => serde_json::from_value(entries.clone()).ok(),
        _ => None,
    })
}

fn has_pending_plan(live: &LiveMessage) -> bool {
    latest_plan(live).is_some_and(|entries| {
        entries.iter().any(|entry| {
            matches!(
                entry.status.trim().to_ascii_lowercase().as_str(),
                "pending" | "in_progress" | "in-progress" | "in progress"
            )
        })
    })
}

fn is_explicit_blocker_or_question(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    text.contains('?')
        || text.contains('？')
        || [
            "请确认",
            "需要你",
            "请提供",
            "无法",
            "不能",
            "缺少",
            "等待",
            "阻塞",
            "cannot",
            "can't",
            "need you",
            "please provide",
            "blocked",
            "waiting",
        ]
        .iter()
        .any(|marker| text.contains(marker) || lower.contains(marker))
}

fn is_explicit_completion(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "已完成",
        "完成了",
        "已经处理",
        "已经修复",
        "成功完成",
        "done",
        "completed",
        "finished",
        "successfully completed",
    ]
    .iter()
    .any(|marker| text.contains(marker) || lower.contains(marker))
}

fn mentions_sensitive_action(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "删除",
        "移除",
        "发布",
        "推送",
        "部署",
        "凭据",
        "密钥",
        "令牌",
        "权限",
        "授权",
        "支付",
        "购买",
        "重置",
        "格式化",
        "delete",
        "remove",
        "publish",
        "push",
        "deploy",
        "release",
        "credential",
        "secret",
        "token",
        "permission",
        "authorize",
        "payment",
        "purchase",
        "reset",
        "format",
        "uninstall",
    ]
    .iter()
    .any(|marker| text.contains(marker) || lower.contains(marker))
}

fn is_action_promise(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if !has_unfinished_promise_ending(text) {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    let action = [
        "运行",
        "执行",
        "修改",
        "测试",
        "转写",
        "安装",
        "查找",
        "搜索",
        "重启",
        "run",
        "execute",
        "modify",
        "test",
        "transcribe",
        "install",
        "search",
    ];
    let has_action = action
        .iter()
        .any(|word| text.contains(word) || lower.contains(word));
    has_action
        && [
            "接下来",
            "下一步",
            "现在",
            "让我",
            "我会",
            "将",
            "用 gpu",
            "i'll",
            "i will",
            "next",
            "now i",
            "let me",
        ]
        .iter()
        .any(|marker| text.contains(marker) || lower.contains(marker))
}

fn has_unfinished_promise_ending(text: &str) -> bool {
    let text = text.trim_end();
    text.ends_with(':') || text.ends_with('：') || text.ends_with("...") || text.ends_with('…')
}
