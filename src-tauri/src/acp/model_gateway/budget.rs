//! 模型选择由网关确认；只有原生上下文参数需要变更时才保留待应用的预算。
use std::collections::BTreeMap;
use std::sync::Arc;

use iyw_codex_harness::AdaptiveCompaction;

use crate::acp::{
    compaction_threshold_config::is_budget_config,
    context_window_config,
    context_window_runtime::{COMPACT_ENV, TOKENS_ENV},
    types::{SessionConfigKindInfo, SessionConfigOptionInfo},
    SessionState,
};

pub(super) fn at_launch(environment: &BTreeMap<String, String>) -> Option<(u64, u64)> {
    let tokens = environment.get(TOKENS_ENV)?.parse().ok()?;
    let compact = environment.get(COMPACT_ENV)?.parse().ok()?;
    Some((tokens, compact))
}

pub(super) fn adaptive(session: &SessionState) -> Option<Arc<AdaptiveCompaction>> {
    let (_, compact) = session.gateway_models.budget?;
    let model = session.current_model.as_deref()?;
    if session.agent_type != crate::models::AgentType::Codex
        || super::route_groups::is_route_group_model(model)
    {
        return None;
    }
    // 切换模型后旧预算可能仍在等待重载，仅接受已确认属于本模型的 Auto 档。
    let option = session
        .config_options
        .as_ref()?
        .iter()
        .find(|option| option.id == crate::acp::compaction_threshold_config::CONFIG_ID)?;
    let SessionConfigKindInfo::Select(select) = &option.kind;
    let auto = select
        .options
        .iter()
        .find(|choice| choice.value == "auto")?;
    if select.current_value != auto.value || auto.description.as_deref() != Some(model) {
        return None;
    }
    let channel = super::route_selection::current().channel;
    AdaptiveCompaction::bind(
        session.external_id.as_deref()?,
        (model, channel.as_deref()),
        compact,
    )
}

pub(super) fn rebind(
    session: &SessionState,
    options: &mut Vec<SessionConfigOptionInfo>,
    target: &str,
) {
    let mut preferences = BTreeMap::from([("model".to_owned(), target.to_owned())]);
    for option in options.iter().filter(|item| is_budget_config(&item.id)) {
        let SessionConfigKindInfo::Select(select) = &option.kind;
        preferences.insert(option.id.clone(), select.current_value.clone());
    }
    // 原模型的手动档位可能不在目标目录中，交给已有的窗口同步按新模型偏好重算。
    let (budget, choices) = match context_window_config::policy(session.agent_type, &preferences) {
        Ok(Some(policy)) => policy,
        Ok(None) => {
            options.retain(|item| !is_budget_config(&item.id));
            return;
        }
        Err(error) => {
            tracing::info!(selected = target, %error, "[ACP] target model requires a new context policy");
            return;
        }
    };
    if session.gateway_models.budget == Some((budget.window, budget.compact)) {
        options.retain(|item| !is_budget_config(&item.id));
        options.extend(choices);
    } else {
        tracing::info!(
            selected = target,
            window = budget.window,
            compact = budget.compact,
            "[ACP] selected model needs a native context budget update"
        );
    }
}
