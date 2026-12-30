//! 受管 SDK 固定为启动时的目录默认模型；实际选择仅存在本连接与已接收的回合内。
use std::{collections::BTreeMap, sync::Arc};

use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

use crate::acp::{
    error::AcpError,
    model_catalog, provider_overlay,
    types::{
        AcpEvent, ConnectionStatus, ModelSwitchCapability, SessionConfigKindInfo,
        SessionConfigOptionInfo, SessionConfigSelectInfo, SessionConfigSelectOptionInfo,
    },
    SessionState,
};
use crate::models::AgentType;
use crate::web::event_bridge::{emit_with_state_gated, EventEmitter};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct ModelRoute {
    pub(crate) native: String,
    pub(crate) selected: String,
    #[serde(skip)]
    pub(super) capabilities: Option<model_catalog::ModelCapabilitySnapshot>,
}

#[derive(Debug, Default)]
pub(crate) struct SessionModels {
    native: Option<String>,
    pub(super) budget: Option<(u64, u64)>,
    adaptive: Option<Arc<iyw_codex_harness::AdaptiveCompaction>>,
    turn: Option<(i64, ModelRoute)>,
}

impl SessionModels {
    pub(crate) fn native(&self) -> Option<&str> {
        self.native.as_deref()
    }

    pub(crate) fn compaction_threshold(&self) -> Option<u64> {
        self.budget.map(|(_, compact)| {
            self.adaptive
                .as_ref()
                .map_or(compact, |policy| policy.threshold())
        })
    }

    pub(crate) fn begin(session: &mut SessionState) {
        session.gateway_models.adaptive = super::budget::adaptive(session);
        let models = &mut session.gateway_models;
        models.turn = None;
        let Some((native, selected)) = models.native().zip(session.current_model.as_deref()) else {
            return;
        };
        if native != selected {
            let route = ModelRoute {
                native: native.to_owned(),
                selected: selected.to_owned(),
                capabilities: model_catalog::model_capabilities_for(session.agent_type, selected),
            };
            models.turn = Some((session.turn_generation, route));
        }
    }

    pub(crate) fn for_turn(&self, generation: i64) -> Option<&ModelRoute> {
        self.turn
            .as_ref()
            .filter(|(id, _)| *id == generation)
            .map(|(_, route)| route)
    }
}

pub(crate) fn enabled(agent: AgentType) -> bool {
    matches!(agent, AgentType::Codex | AgentType::ClaudeCode)
        && super::base_url(agent == AgentType::ClaudeCode).is_some()
}

pub(super) fn routes_endpoint(agent: AgentType, path: &str) -> bool {
    match agent {
        AgentType::Codex => matches!(
            path,
            "/v1/responses" | "/v1/responses/compact" | "/v1/chat/completions"
        ),
        AgentType::ClaudeCode => matches!(
            path.strip_prefix("/anthropic").unwrap_or(path),
            "/v1/messages" | "/v1/messages/count_tokens"
        ),
        _ => false,
    }
}

pub(crate) fn prepare_launch(
    session: &mut SessionState,
    preferences: &mut BTreeMap<String, String>,
    environment: &mut BTreeMap<String, String>,
) -> Result<(), AcpError> {
    let agent = session.agent_type;
    if !enabled(agent) {
        return Ok(());
    }
    let base = environment.get(provider_overlay::provider_base_url_env_key(agent));
    let local = super::base_url(agent == AgentType::ClaudeCode);
    if local.is_none() || base != local.as_ref() {
        return Err(AcpError::protocol(
            "Managed model gateway is not bound to this connection",
        ));
    }
    let ids = model_catalog::model_ids_for(agent);
    let native = ids
        .first()
        .copied()
        .ok_or_else(|| AcpError::protocol("No managed model is available"))?;
    let selected = session
        .current_model
        .get_or_insert_with(|| native.to_owned());
    // 这里只校验模型在目录里：会话在启动/重连时重新走这一步，不能被「停用」拦下，
    // 否则停用一个模型会把正在用它（或曾经用它）的会话搞断。停用只拦新选择。
    if !in_catalog(agent, selected) {
        tracing::warn!(agent = %agent, "[ACP] requested model missing from session catalog");
        return Err(AcpError::protocol(
            "Selected model is unavailable. Choose another model manually.",
        ));
    }
    // 预算在进入这里前已经按实际模型计算，不能再用默认值覆盖。
    environment.insert(
        provider_overlay::provider_model_env_key(agent).into(),
        native.into(),
    );
    preferences.insert("model".into(), native.into());
    session.gateway_models.native = Some(native.into());
    session.gateway_models.budget = super::budget::at_launch(environment);
    tracing::info!(agent = %agent, native, selected = selected.as_str(), "[ACP] local session model bound");
    Ok(())
}

fn model_option(options: &mut [SessionConfigOptionInfo]) -> Option<&mut SessionConfigSelectInfo> {
    let option = options
        .iter_mut()
        .find(|option| option.id == "model" || option.category.as_deref() == Some("model"))?;
    let SessionConfigKindInfo::Select(select) = &mut option.kind;
    Some(select)
}

/// 路由组不在模型目录里：它就是模型名，实际模型由 Fusion 决定。
/// 组快照来自模型目录接口（`/v1/models` 的 `route_groups`），与模型同一份来源。
///
/// 快照是进程内的，重启后要等目录刷新。刷新之前不能因为「本机还没有组名单」
/// 就拒绝已保存的选择，否则每次启动都会把用户的路由组挡在门外。
fn in_catalog(agent: AgentType, model: &str) -> bool {
    if super::route_groups::is_route_group_model(model) {
        return !super::route_groups::loaded()
            || super::route_groups::options()
                .iter()
                .any(|group| group.value == model);
    }
    model_catalog::model_ids_for(agent).contains(&model)
}

/// 新选择还必须落在用户启用的模型里：停用的模型不出现在选择器里，也拒绝切过去。
/// 重连/续跑走 [`in_catalog`]，不看停用设置。
fn selectable(agent: AgentType, model: &str) -> bool {
    in_catalog(agent, model)
        && (super::route_groups::is_route_group_model(model)
            || !super::super::model_availability::chat_model_disabled(model))
}

// SDK 每次更新权限或推理档位都会带回默认模型，界面继续显示网关已经确认的真实选择。
// 路由组行由前端按同一份目录数据单独渲染，这里只列模型目录，避免同一个组出现两行。
pub(crate) fn project(session: &SessionState, options: &mut [SessionConfigOptionInfo]) {
    if session.gateway_models.native().is_none() {
        return;
    }
    let Some(model) = model_option(options) else {
        return;
    };
    if let Some(selected) = &session.current_model {
        model.current_value.clone_from(selected);
    }
    model.groups.clear();
    // 停用设置是进程级缓存（见 `model_availability`），每次投影都读最新值，
    // 设置页改完不用重连会话就能生效。
    let availability = super::super::model_availability::current();
    model.options = model_catalog::model_ids_for(session.agent_type)
        .into_iter()
        // 停用的模型不出现在选择器里；当前选择被停用时单独补回一行，
        // 否则界面会显示一个不在候选里的值（目录变化同样保留当前选择）。
        .filter(|id| {
            availability.auto.chat
                || !availability.is_disabled(super::super::model_availability::ModelKind::Chat, id)
                || session.current_model.as_deref() == Some(*id)
        })
        .map(|id| SessionConfigSelectOptionInfo {
            value: id.to_owned(),
            name: id.to_owned(),
            description: None,
        })
        .collect();
}

fn selection(session: &SessionState, target: &str) -> Result<AcpEvent, sacp::Error> {
    if !session.selectors_ready || session.external_id.is_none() || !enabled(session.agent_type) {
        return Err(sacp::util::internal_error(
            "Model gateway session is not ready",
        ));
    }
    let mut options = session.config_options.clone().unwrap_or_default();
    project(session, &mut options);
    if !selectable(session.agent_type, target) {
        return Err(sacp::util::internal_error(
            "Selected model is unavailable. Choose another model manually.",
        ));
    }
    let model = model_option(&mut options)
        .ok_or_else(|| sacp::util::internal_error("Missing model selector"))?;
    model.current_value = target.to_owned();
    super::budget::rebind(session, &mut options, target);
    Ok(AcpEvent::SessionConfigOptions {
        model_switch_capability: ModelSwitchCapability::Interactive,
        config_options: options,
    })
}

pub(crate) async fn try_switch(
    state: &Arc<RwLock<SessionState>>,
    emitter: &EventEmitter,
    target: &str,
) -> Result<bool, sacp::Error> {
    let (previous, generation, external_id, event) = {
        let session = state.read().await;
        if session.gateway_models.native().is_none() {
            return Ok(false);
        }
        let event = selection(&session, target).map_err(|error| {
            tracing::warn!(agent = %session.agent_type, %error,
                "[ACP] local model selection rejected");
            error
        })?;
        (
            session.current_model.clone(),
            session.turn_generation,
            session.external_id.clone(),
            event,
        )
    };
    // 和开始下一轮共用状态写锁。旧回调不能覆盖新回合已锁定的选择。
    let accepted = emit_with_state_gated(state, emitter, event, |session| {
        !session.turn_in_flight
            && !session.turn_completion_pending
            && session.status == ConnectionStatus::Connected
            && session.current_model == previous
            && session.external_id == external_id
            && session.turn_generation == generation
    })
    .await;
    if !accepted {
        tracing::warn!(
            selected = target,
            "[ACP] session changed during local model selection"
        );
        return Err(sacp::util::internal_error(
            "Session changed before the model could be applied",
        ));
    }
    tracing::info!(previous = ?previous, selected = target, "[ACP] session model confirmed by local gateway");
    Ok(true)
}
