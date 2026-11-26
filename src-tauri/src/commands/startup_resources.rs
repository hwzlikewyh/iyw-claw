use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use sea_orm::DatabaseConnection;
use tokio::sync::watch;

use crate::{acp::error::AcpError, models::AgentType};

type Ready = Result<(), String>;
type Gate = watch::Sender<Option<Ready>>;

fn gate() -> &'static Gate {
    static STATE: OnceLock<Gate> = OnceLock::new();
    STATE.get_or_init(|| watch::channel(Some(Err("应用尚未开始运行资源准备".into()))).0)
}
fn gateways() -> &'static Mutex<HashMap<AgentType, Ready>> {
    static STATE: OnceLock<Mutex<HashMap<AgentType, Ready>>> = OnceLock::new();
    STATE.get_or_init(Mutex::default)
}

/// 由应用启动任务持有；会话只等待这一轮结果，不触发磁盘扫描。
pub struct StartupResources(bool);

pub fn begin() -> StartupResources {
    gate().send_replace(None);
    StartupResources(false)
}
impl StartupResources {
    pub async fn finish(mut self, conn: &DatabaseConnection) {
        let result = prepare_gateways(conn).await;
        gate().send_replace(Some(result));
        self.0 = true;
    }
}
impl Drop for StartupResources {
    fn drop(&mut self) {
        if !self.0 {
            gate().send_replace(Some(Err("应用启动准备未完成，请重新启动原助理".into())));
        }
    }
}
pub(crate) async fn wait() -> Result<(), AcpError> {
    let mut state = gate().subscribe();
    loop {
        if let Some(result) = state.borrow().clone() {
            return result.map_err(AcpError::protocol);
        }
        state
            .changed()
            .await
            .map_err(|_| AcpError::protocol("应用启动准备已中断"))?;
    }
}
pub(crate) fn record_gateway(agent: AgentType, result: Ready) {
    gateways()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(agent, result);
}
pub(crate) async fn require_gateway(agent: AgentType) -> Result<(), AcpError> {
    wait().await?;
    gateways()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(&agent)
        .cloned()
        .unwrap_or_else(|| Err(format!("{agent} 的运行资源尚未准备，请在设置中启用或修复")))
        .map_err(AcpError::protocol)
}
async fn prepare_gateways(conn: &DatabaseConnection) -> Ready {
    let settings = crate::db::service::agent_setting_service::list_map_by_agent_type(conn)
        .await
        .map_err(|error| error.to_string())?;
    let mut agents: std::collections::BTreeSet<_> = settings.keys().copied().collect();
    agents.extend(crate::models::agent::BUILTIN_AGENT_TYPES.iter().copied());
    for agent in agents {
        let setting = settings.get(&agent);
        let enabled = setting.map_or_else(
            || crate::db::service::agent_setting_service::default_enabled(agent),
            |setting| setting.enabled,
        );
        let version = setting.and_then(|setting| setting.installed_version.as_deref());
        if !enabled || !crate::internal_xinghe_worker::installation_available(agent, version) {
            continue;
        }
        if let Err(error) =
            crate::commands::experts::ensure_builtin_gateway_skill_ready(agent).await
        {
            tracing::warn!(agent = %agent, %error, "[startup-resources] gateway preparation failed");
        }
    }
    Ok(())
}
