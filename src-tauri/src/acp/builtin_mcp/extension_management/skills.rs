use super::{cancelled, command_error, invalid, matches_query, page, success, Management};
use crate::acp::types::{AgentSkillFile, AgentSkillScope};
use crate::commands::{acp, skill_inventory as inventory, skill_market};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use inventory::{
    LogicalSkillInventoryItem as Skill, SkillActivationSetRequest, SkillInventorySnapshot,
};
use rmcp::{model::CallToolResult, ErrorData};
use serde_json::{json, Value};
use std::path::Path;

type Target = (String, AgentSkillScope);

impl Management<'_> {
    fn workspace(&self) -> String {
        self.authority.cwd().to_string_lossy().into_owned()
    }

    async fn inventory(&self) -> Result<SkillInventorySnapshot, ErrorData> {
        inventory::skill_inventory_list_core(self.db(), Some(&self.workspace()))
            .await
            .map_err(|_| invalid("无法读取当前工作区技能清单"))
    }

    pub(super) async fn skills(
        &self,
        query: Option<String>,
        offset: Option<usize>,
    ) -> Result<CallToolResult, ErrorData> {
        let snapshot = self.inventory().await?;
        let items = snapshot
            .skills
            .iter()
            .filter(|item| matches_query(&query, &[&item.skill_id, &item.name]))
            .map(|item| self.skill_view(item));
        Ok(success("list_skills", page(items, offset)))
    }

    fn skill_view(&self, skill: &Skill) -> Value {
        let state = skill
            .agent_states
            .iter()
            .find(|s| s.agent_type == self.authority.agent_type());
        let sources: Vec<_> = skill
            .observations
            .iter()
            .map(|item| {
                json!({"ownership":item.ownership,"read_only":item.read_only,
                "market_id":item.market_skill_id,"version":item.installed_version,
                "plugin_slug":item.plugin_slug})
            })
            .collect();
        json!({"skill_id":skill.skill_id,"name":skill.name,"scope":skill.scope,
            "status":skill.status,"sources":sources,
            "effective_enabled":state.map(|s|s.effective_enabled),
            "actual_enabled":state.map(|s|s.actual_enabled),
            "required_by":state.map(|s|&s.required_by)})
    }

    pub(super) async fn import_skill(
        &self,
        target: Target,
        directory: String,
    ) -> Result<CallToolResult, ErrorData> {
        let id = acp::validate_skill_id(&target.0).map_err(|_| invalid("技能 ID 无效"))?;
        if !Path::new(&directory).is_absolute()
            || directory.starts_with(r"\\")
            || directory.starts_with("//")
            || directory.chars().any(char::is_control)
        {
            return Err(invalid("请指定本机技能目录绝对路径"));
        }
        if self
            .inventory()
            .await?
            .skills
            .iter()
            .any(|s| s.skill_id == id && s.scope == target.1)
        {
            return Err(invalid("技能已存在，请直接检查或启用现有技能"));
        }
        let prompt = format!("将本机目录 {} 作为新技能 {} 导入{}？目录须含 SKILL.md，可能包含脚本。不会覆盖已安装技能。",directory,id,scope_label(target.1));
        if !self.confirm(prompt, "导入技能").await? {
            return Ok(cancelled("import_skill"));
        }
        let files = tokio::task::spawn_blocking(move || load_files(&directory))
            .await
            .map_err(|_| invalid("本机技能目录读取中断"))??;
        super::ensure_active(&self.authority, &self.request_cancel)?;
        let context = (
            self.authority.agent_type(),
            target.1,
            Some(self.workspace()),
        );
        let saved = acp::import_new_skill(self.db(), context, (id, files))
            .await
            .map_err(|_| invalid("导入未完成，请检查技能名称、写入权限及现有库存"))?;
        Ok(success(
            "import_skill",
            json!({"skill_id":saved.id,"scope":saved.scope,
            "enabled":saved.enabled,"session_reload_may_be_required":true}),
        ))
    }

    pub(super) async fn change_skill(
        &self,
        target: Target,
        enabled: Option<bool>,
    ) -> Result<CallToolResult, ErrorData> {
        let snapshot = self.inventory().await?;
        let skill = find(&snapshot, &target).ok_or_else(|| invalid("该范围内没有此技能"))?;
        validate_target(skill)?;
        let (operation, label) = match enabled {
            Some(true) => ("set_skill_enabled", "启用技能"),
            Some(false) => ("set_skill_enabled", "停用技能"),
            None => ("uninstall_skill", "卸载技能"),
        };
        let effect = if enabled.is_some() {
            "影响当前智能体的技能选择。"
        } else {
            "将移除该范围的技能文件及其分发副本，市场条目保留。"
        };
        let prompt = format!(
            "{} {}（{}）？{}",
            label,
            skill.skill_id,
            scope_label(skill.scope),
            effect
        );
        if !self.confirm(prompt, label).await? {
            return Ok(cancelled(operation));
        }
        if let Some(enabled) = enabled {
            return self.set_skill(target, (snapshot.revision, enabled)).await;
        }
        if self.inventory().await?.revision != snapshot.revision {
            return Err(invalid("技能清单已变化，请重新核对要卸载的技能"));
        }
        self.remove_skill(skill).await
    }

    async fn set_skill(
        &self,
        (skill_id, scope): Target,
        (revision, enabled): (String, bool),
    ) -> Result<CallToolResult, ErrorData> {
        let request = SkillActivationSetRequest {
            skill_id,
            scope,
            agent_type: self.authority.agent_type(),
            enabled,
            workspace_path: Some(self.workspace()),
            expected_revision: Some(revision),
            sync_mode: None,
        };
        let result = inventory::skill_activation_set_core(self.db(), request)
            .await
            .map_err(|_| invalid("无法更新技能，检查依赖、范围和清单版本"))?;
        let view = json!({"skill_id":result.skill_id,"scope":result.scope,"status":result.status,
            "requested_enabled":enabled,"effective_enabled":result.effective_enabled,
            "actual_enabled":result.actual_enabled,"session_reload_may_be_required":true});
        if result.error.is_some()
            || result.actual_enabled != enabled
            || result.effective_enabled != enabled
        {
            return Ok(CallToolResult::structured_error(json!({
                "success":false,"operation":"set_skill_enabled","result":view
            })));
        }
        Ok(success("set_skill_enabled", view))
    }

    async fn remove_skill(&self, skill: &Skill) -> Result<CallToolResult, ErrorData> {
        let market_id = skill
            .observations
            .iter()
            .find_map(|s| s.market_skill_id.as_ref());
        if let Some(id) = market_id {
            skill_market::uninstall_core(self.db(), id.clone())
                .await
                .map_err(command_error)?;
        } else {
            acp::acp_delete_agent_skill(
                self.authority.agent_type(),
                skill.scope,
                skill.skill_id.clone(),
                Some(self.workspace()),
            )
            .await
            .map_err(|_| invalid("卸载未完成，请检查技能只读状态、归属和依赖"))?;
        }
        let after = self.inventory().await?;
        let remaining = find(&after, &(skill.skill_id.clone(), skill.scope));
        let removed = remaining.is_none_or(|item| {
            market_id.is_some_and(|id| {
                item.observations
                    .iter()
                    .all(|s| s.market_skill_id.as_ref() != Some(id))
            })
        });
        let result = json!({"skill_id":skill.skill_id,"scope":skill.scope,
            "removed":removed,"remaining":remaining.map(|item|self.skill_view(item)),
            "session_reload_may_be_required":true});
        if !removed {
            return Ok(CallToolResult::structured_error(
                json!({"success":false,"result":result}),
            ));
        }
        Ok(success("uninstall_skill", result))
    }
}

fn scope_label(scope: AgentSkillScope) -> &'static str {
    match scope {
        AgentSkillScope::Global => "全局共享技能目录",
        AgentSkillScope::Project => "当前项目技能目录",
    }
}

fn find<'a>(inventory: &'a SkillInventorySnapshot, target: &Target) -> Option<&'a Skill> {
    inventory
        .skills
        .iter()
        .find(|s| s.skill_id == target.0 && s.scope == target.1)
}

fn validate_target(skill: &Skill) -> Result<(), ErrorData> {
    if skill.conflict || skill.duplicate || skill.observations.iter().all(|o| o.read_only) {
        return Err(invalid("请先在设置中处理只读技能、冲突或重复安装"));
    }
    if skill.observations.iter().any(|o| o.plugin_slug.is_some()) {
        return Err(invalid("插件技能须通过所属插件管理"));
    }
    Ok(())
}

fn load_files(directory: &str) -> Result<Vec<AgentSkillFile>, ErrorData> {
    let package = crate::acp::skill_package::read_local_skill(Path::new(directory))
        .map_err(|_| invalid("技能目录校验失败，请核对入口、大小、文件路径和链接"))?;
    Ok(package
        .files
        .into_iter()
        .map(|file| AgentSkillFile {
            path: file.path.to_string_lossy().replace('\\', "/"),
            content_base64: STANDARD.encode(file.bytes),
        })
        .collect())
}
