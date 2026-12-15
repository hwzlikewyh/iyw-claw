use super::{cancelled, command_error, invalid, success, Management, PAGE_SIZE};
use crate::commands::skill_market::{self, SkillMarketListParams, SkillPackageType};
use rmcp::{model::CallToolResult, ErrorData};
use serde_json::json;

impl Management<'_> {
    pub(super) async fn search(
        &self,
        query: Option<String>,
        page: Option<u32>,
    ) -> Result<CallToolResult, ErrorData> {
        if page == Some(0)
            || query
                .as_deref()
                .is_some_and(|text| text.chars().count() > 256)
        {
            return Err(invalid("请核对搜索关键词和页码"));
        }
        let params = SkillMarketListParams {
            view: "market".into(),
            visibility: None,
            publisher_type: None,
            category: None,
            q: query,
            page: Some(page.unwrap_or(1)),
            page_size: Some(PAGE_SIZE),
        };
        let result = skill_market::list_core(self.db(), params)
            .await
            .map_err(command_error)?;
        let items: Vec<_> = result.items.into_iter().map(|item| {
            let version = item.current_version;
            let plugin = version.plugin.as_ref();
            json!({"market_id":item.id,"name":item.display_name,"slug":item.slug,
                "publisher":item.publisher_type,"kind":version.package_type,
                "version":version.version,"installed_version":item.installed_version,
                "plugin_slug":plugin.map(|p|&p.name),"plugin_schema":plugin.map(|p|p.schema_version)})
        }).collect();
        Ok(success(
            "market_search",
            json!({
                "page":result.page,"page_size":result.page_size,"total":result.total,"items":items
            }),
        ))
    }

    pub(super) async fn install_skill(
        &self,
        id: String,
        version: String,
    ) -> Result<CallToolResult, ErrorData> {
        let detail = skill_market::detail_core(self.db(), id.clone(), Some(version.clone()))
            .await
            .map_err(command_error)?;
        let item = detail.skill;
        if item.id != id
            || item.current_version.version != version
            || item.current_version.package_type == SkillPackageType::Plugin
        {
            return Err(invalid("请核对技能 ID、指定版本和包类型。插件需单独安装。"));
        }
        let question = format!(
            "安装市场技能 {}（ID {}，版本 {}，发布者类型 {}，直接依赖 {} 项）并提供给当前智能体？已安装的同名市场版本可能更新。技能可包含脚本。",
            item.slug, id, version, item.publisher_type, item.current_version.dependencies.len()
        );
        if !self.confirm(question, "安装技能").await? {
            return Ok(cancelled("install_skill"));
        }
        skill_market::install_core(
            self.db(),
            id.clone(),
            version.clone(),
            vec![self.authority.agent_type()],
        )
        .await
        .map_err(command_error)?;
        let verified = crate::commands::acp::installed_market_skill_versions()
            .get(&id.parse::<i64>().map_err(|_| invalid("市场 ID 无效"))?)
            == Some(&version);
        if !verified {
            return Ok(CallToolResult::structured_error(json!({
                "success":false,"code":"skill_install_unverified","operation":"install_skill",
                "market_id":id,"skill_id":item.slug,"version":version,"effectMayHaveOccurred":true
            })));
        }
        Ok(success(
            "install_skill",
            json!({"market_id":id,"skill_id":item.slug,
            "version":version,"version_verified":verified,"session_reload_may_be_required":true}),
        ))
    }
}
