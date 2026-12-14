use std::sync::{OnceLock, RwLock as StdRwLock};

use chrono::Utc;
use sea_orm::DatabaseConnection;
use tokio_util::sync::CancellationToken;

use super::revocation::CapabilityRevocationMonitor;
use super::{
    evaluate, AgentSubject, Capability, CapabilityDecision, CapabilityPolicyStore,
    CapabilityRequest, DenialCode, PolicySubject,
};
use crate::acp::runtime_host_policy;
use crate::app_error::AppCommandError;
use crate::db::service::{agent_setting_service, capability_preference_service};
use crate::models::agent::AgentType;

const AGENT_SUBJECT_KIND: &str = "agent";
const CLIENT_SUBJECT_KIND: &str = "client";
const CLIENT_SUBJECT_ID: &str = "global";
#[derive(Clone)]
pub struct CapabilityEnforcer {
    pub(super) conn: DatabaseConnection,
    pub(super) store: CapabilityPolicyStore,
}

impl CapabilityEnforcer {
    pub fn new(conn: DatabaseConnection, store: CapabilityPolicyStore) -> Self {
        Self { conn, store }
    }

    pub async fn require_client(
        &self,
        capability: Capability,
        runtime_verified: bool,
    ) -> Result<(), AppCommandError> {
        require_enabled(
            self.client_decision(capability, runtime_verified).await?,
            capability,
        )
    }

    pub async fn require_existing_agent(
        &self,
        agent_type: AgentType,
        capability: Capability,
        runtime_verified: bool,
    ) -> Result<(), AppCommandError> {
        require_enabled(
            self.existing_agent_decision(agent_type, capability, runtime_verified)
                .await?,
            capability,
        )
    }

    pub async fn require_existing_agent_for_conversation(
        &self,
        agent_type: AgentType,
        conversation_id: Option<i32>,
        capability: Capability,
        runtime_verified: bool,
    ) -> Result<(), AppCommandError> {
        if let Some(ceiling) = self
            .bot_capability_ceiling(agent_type, conversation_id)
            .await?
        {
            if !ceiling.allows(capability) {
                return Err(AppCommandError::permission_denied(
                    "Capability exceeds the Bot permission ceiling",
                )
                .with_detail("bot_capability_denied"));
            }
        }
        self.require_existing_agent(agent_type, capability, runtime_verified)
            .await
    }

    pub(crate) async fn require_agent_install(
        &self,
        agent_type: AgentType,
    ) -> Result<(), AppCommandError> {
        let mut request = self
            .agent_request(agent_type, Capability::AgentLaunch, true)
            .await?;
        tracing::info!(
            agent = %agent_type,
            local_launch_enabled = request.local_enabled,
            "[capability-policy] Checking Agent version management authorization"
        );
        // 本地开关只控制启动；版本管理仍校验编译支持和平台策略，不修改启用偏好。
        request.local_enabled = true;
        require_enabled(
            evaluate(&request, &self.store.view().await, Utc::now()),
            Capability::AgentLaunch,
        )
    }

    pub async fn monitor_client(
        &self,
        capability: Capability,
        runtime_verified: bool,
        cancel_target: Option<CancellationToken>,
    ) -> Result<CapabilityRevocationMonitor, AppCommandError> {
        self.require_client(capability, runtime_verified).await?;
        Ok(CapabilityRevocationMonitor::spawn(
            self.clone(),
            None,
            None,
            capability,
            runtime_verified,
            cancel_target,
        ))
    }

    pub async fn monitor_existing_agent(
        &self,
        agent_type: AgentType,
        capability: Capability,
        runtime_verified: bool,
        cancel_target: Option<CancellationToken>,
    ) -> Result<CapabilityRevocationMonitor, AppCommandError> {
        self.require_existing_agent(agent_type, capability, runtime_verified)
            .await?;
        Ok(CapabilityRevocationMonitor::spawn(
            self.clone(),
            Some(agent_type),
            None,
            capability,
            runtime_verified,
            cancel_target,
        ))
    }

    pub async fn monitor_existing_agent_for_conversation(
        &self,
        agent_type: AgentType,
        conversation_id: i32,
        capability: Capability,
        runtime_verified: bool,
        cancel_target: Option<CancellationToken>,
    ) -> Result<CapabilityRevocationMonitor, AppCommandError> {
        self.require_existing_agent_for_conversation(
            agent_type,
            Some(conversation_id),
            capability,
            runtime_verified,
        )
        .await?;
        Ok(CapabilityRevocationMonitor::spawn(
            self.clone(),
            Some(agent_type),
            Some(conversation_id),
            capability,
            runtime_verified,
            cancel_target,
        ))
    }

    async fn client_decision(
        &self,
        capability: Capability,
        runtime_verified: bool,
    ) -> Result<CapabilityDecision, AppCommandError> {
        let request = CapabilityRequest {
            subject: PolicySubject::Client,
            capability,
            compiled_support: capability.compiled_support(),
            local_enabled: capability_preference_service::get_enabled(
                &self.conn,
                CLIENT_SUBJECT_KIND,
                CLIENT_SUBJECT_ID,
                capability.key(),
            )
            .await
            .map_err(AppCommandError::from)?,
            runtime_verified,
        };
        Ok(evaluate(&request, &self.store.view().await, Utc::now()))
    }

    async fn existing_agent_decision(
        &self,
        agent_type: AgentType,
        capability: Capability,
        runtime_verified: bool,
    ) -> Result<CapabilityDecision, AppCommandError> {
        let request = self
            .agent_request(agent_type, capability, runtime_verified)
            .await?;
        Ok(evaluate(&request, &self.store.view().await, Utc::now()))
    }

    pub(crate) async fn runtime_host_policy(
        &self,
        agent_type: AgentType,
        conversation_id: Option<i32>,
    ) -> Result<runtime_host_policy::RuntimeHostPolicy, AppCommandError> {
        runtime_host_policy::resolve_with_enforcer(self, agent_type, conversation_id).await
    }

    pub(crate) async fn bot_capability_ceiling(
        &self,
        agent_type: AgentType,
        conversation_id: Option<i32>,
    ) -> Result<Option<crate::db::service::bot_group_service::BotCapabilityCeiling>, AppCommandError>
    {
        let Some(conversation_id) = conversation_id else {
            return Ok(None);
        };
        let unavailable = || {
            AppCommandError::permission_denied("Bot session is unavailable")
                .with_detail("bot_profile_unavailable")
        };
        let access = crate::db::service::bot_group_service::member_access(
            &self.conn,
            conversation_id,
        )
        .await
        .map_err(|error| {
            tracing::warn!(conversation_id, %error, "[bot-groups] Member policy unavailable");
            unavailable()
        })?;
        if let Some(access) = access {
            if access.bot.agent_type != agent_type.as_wire().as_ref() {
                return Err(unavailable());
            }
            return Ok(Some(access.capabilities()));
        }
        Ok(None)
    }

    pub(in crate::acp) async fn policy_view(&self) -> super::PolicySnapshotView {
        self.store.view().await
    }

    pub(in crate::acp) async fn agent_request(
        &self,
        agent_type: AgentType,
        capability: Capability,
        runtime_verified: bool,
    ) -> Result<CapabilityRequest, AppCommandError> {
        let platform_id = crate::acp::version_center::platform_id(&self.conn, agent_type)
            .await
            .ok();
        if platform_id.is_none() {
            tracing::debug!(
                agent = %agent_type,
                "[capability-policy] local mode is using the registry identity"
            );
        }
        let local_enabled = self
            .agent_local_enabled(agent_type, platform_id.as_deref(), capability)
            .await?;
        Ok(CapabilityRequest {
            subject: PolicySubject::Agent(AgentSubject {
                platform_id: platform_id
                    .unwrap_or_else(|| crate::acp::registry::registry_id_for(agent_type).into()),
                is_existing_agent: agent_type.is_legacy_builtin(),
            }),
            capability,
            compiled_support: capability.compiled_support(),
            local_enabled,
            runtime_verified,
        })
    }

    async fn agent_local_enabled(
        &self,
        agent_type: AgentType,
        platform_id: Option<&str>,
        capability: Capability,
    ) -> Result<bool, AppCommandError> {
        if capability == Capability::AgentLaunch {
            let setting = agent_setting_service::get_by_agent_type(&self.conn, agent_type)
                .await
                .map_err(AppCommandError::from)?;
            return Ok(setting
                .as_ref()
                .map(|value| value.enabled)
                .unwrap_or_else(|| agent_setting_service::default_enabled(agent_type)));
        }
        let Some(platform_id) = platform_id else {
            return Ok(true);
        };
        let enabled = self.agent_preference(platform_id, capability).await?;
        if capability.requires_host_execution() {
            return Ok(enabled
                && self
                    .agent_preference(platform_id, Capability::HostExecution)
                    .await?);
        }
        Ok(enabled)
    }

    async fn agent_preference(
        &self,
        platform_id: &str,
        capability: Capability,
    ) -> Result<bool, AppCommandError> {
        capability_preference_service::get_enabled(
            &self.conn,
            AGENT_SUBJECT_KIND,
            platform_id,
            capability.key(),
        )
        .await
        .map_err(AppCommandError::from)
    }
}

fn require_enabled(
    decision: CapabilityDecision,
    capability: Capability,
) -> Result<(), AppCommandError> {
    if decision.enabled {
        return Ok(());
    }
    let code = decision
        .denial_code
        .unwrap_or(DenialCode::RemotePolicyDenied);
    tracing::warn!(
        capability = capability.key(),
        denial_code = code.key(),
        revision = decision.revision,
        "[capability-policy] Execution denied"
    );
    Err(denied(code))
}

pub(super) fn denied(code: DenialCode) -> AppCommandError {
    AppCommandError::permission_denied("Capability is disabled").with_detail(code.key())
}

fn runtime_slot() -> &'static StdRwLock<Option<CapabilityEnforcer>> {
    static SLOT: OnceLock<StdRwLock<Option<CapabilityEnforcer>>> = OnceLock::new();
    SLOT.get_or_init(|| StdRwLock::new(None))
}

pub fn install_runtime_enforcer(enforcer: CapabilityEnforcer) {
    *runtime_slot()
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(enforcer);
}

pub fn notify_runtime_policy_change() {
    if let Ok(enforcer) = runtime_enforcer() {
        enforcer.store.notify_change();
    }
}

pub fn runtime_enforcer() -> Result<CapabilityEnforcer, AppCommandError> {
    runtime_slot()
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .ok_or_else(|| denied(DenialCode::RemotePolicyMissing))
}

pub async fn require_runtime_agent(
    agent_type: AgentType,
    capability: Capability,
    runtime_verified: bool,
) -> Result<(), AppCommandError> {
    runtime_enforcer()?
        .require_existing_agent(agent_type, capability, runtime_verified)
        .await
}

pub async fn require_runtime_client(
    capability: Capability,
    runtime_verified: bool,
) -> Result<(), AppCommandError> {
    runtime_enforcer()?
        .require_client(capability, runtime_verified)
        .await
}
