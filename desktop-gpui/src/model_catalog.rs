use crate::{model_picker::RouteCatalog, selector_data::Model};
use crate::service::{local, Service};
use serde_json::{json, Value};
use std::time::Duration;

const CATALOG_TIMEOUT: Duration = Duration::from_secs(35);

fn catalog_error(message: &str) -> bool {
    message.contains("Agent platform catalog")
        || message.contains("Agent platform id is unavailable")
}

fn explanation(message: &str) -> String {
    if catalog_error(message) {
        return "智能体目录暂时不可用，请检查网络后重试。".into();
    }
    if message.contains("Sign in") || message.contains("authentication_failed") {
        return "请先登录，再加载模型。".into();
    }
    if message.contains("Gateway model") || message.contains("fetch gateway models") {
        return "模型服务暂时不可用，请稍后重试。".into();
    }
    let detail = crate::request_error::sanitize(message);
    if detail
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    {
        return detail;
    }
    "无法加载模型，请检查网络和账号后重试。".into()
}

impl Service {
    pub(crate) fn agent_models(&self, agent: &str) -> Result<Vec<Model>, String> {
        Model::parse(&self.agent_model_payload(agent)?)
    }

    pub(crate) fn agent_model_catalog(&self, agent: &str) -> Result<(Vec<Model>, RouteCatalog), String> {
        let data = self.agent_model_payload(agent)?;
        Ok((Model::parse(&data)?, RouteCatalog::parse(&data)))
    }

    fn agent_model_payload(&self, agent: &str) -> Result<Value, String> {
        let load = || self.call::<Value>("iyw_account_list_models", json!({"agentType":agent}));
        match load() {
            Ok(data) => Ok(data),
            Err(error) if catalog_error(&error) => {
                // 首次启动或旧目录被拒绝时，先走受信的目录校验，再按同一智能体重新查询一次。
                self.refresh_platforms().map_err(|_| explanation(&error))?;
                load().map_err(|e| explanation(&e))
            }
            Err(error) => Err(explanation(&error)),
        }
    }

    fn refresh_platforms(&self) -> Result<(), String> {
        if let Some(host) = local::current() {
            let state = host.state.clone();
            return local::invoke(
                &host,
                ("agent_version_center_refresh", CATALOG_TIMEOUT),
                async move {
                    state
                        .agent_catalog
                        .refresh(&state.db.conn)
                        .await
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                },
            );
        }
        self.call::<Value>("agent_version_center_refresh", json!({}))
            .map(|_| ())
    }
}

impl crate::selector_state::Catalog {
    pub(crate) fn should_load(&self, opened: bool) -> bool {
        const REUSE: Duration = Duration::from_secs(60);
        if self.loading {
            return false;
        }
        if self.fetched_at.is_none() {
            return true;
        }
        // 同一账号下快速重开直接显示现有选项。失败和空目录允许用户立即重试。
        opened
            && (self.error.is_some()
                || self.models.is_empty()
                || self.fetched_at.is_some_and(|at| at.elapsed() >= REUSE))
    }
}
