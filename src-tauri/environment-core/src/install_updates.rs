//! 更新检查和预下载不创建激活事务。安装只能使用当前应用、系统和架构的绑定。
use super::{inventory, platform, FusionClient, Layout, ResolveRequest};
use crate::model::{EnvironmentAction, EnvironmentPlan, EnvironmentSnapshot, InventoryEntry};
use anyhow::{bail, Context, Result};
use serde_json::json;

pub(super) fn request(
    layout: &Layout,
    version: &str,
    inventory: Vec<InventoryEntry>,
) -> Result<ResolveRequest> {
    let (target, arch, _) = platform();
    Ok(ResolveRequest {
        os_version: crate::system_compatibility::current_version().map_err(anyhow::Error::msg)?,
        schema_version: 1,
        installation_id: super::installation_id(layout)?,
        client_version: version.to_owned(),
        pc_version: version.to_owned(),
        channel: "stable",
        runtime: "desktop",
        target,
        arch,
        inventory,
    })
}

pub fn run(
    version: &str,
    command: &str,
    selection: (Option<String>, Option<String>),
) -> Result<()> {
    let layout = Layout::resolve()?;
    layout.ensure()?;
    let _lock = super::environment_lock(&layout)?;
    if command == "apply-update" {
        crate::activation_journal::recover(&layout, None)?;
    }
    let current = inventory::load_current(&layout)?.context("请先修复运行环境")?;
    let inventory = inventory::installation_inventory(&layout, Some(&current), false);
    let request = request(&layout, version, inventory)?;
    if current.target != request.target
        || current.arch != request.arch
        || current.pc_version != version
    {
        bail!("环境清单与当前应用不匹配，请先修复运行环境")
    }
    let client = FusionClient::new()?;
    let mut plan = client.resolve(&request)?;
    super::validate_plan(&plan, version, &request.target, &request.arch)?;
    plan.actions
        .retain(|a| !matches!(a.component_id.as_str(), "agent-reach" | "opencli"));
    crate::browser_selection::apply(&mut plan, &layout, Some(&current), None)?;
    let check = Check {
        layout: &layout,
        client: &client,
        request: &request,
        current: &current,
    };
    if command == "check-updates" {
        return check.report(&plan);
    }
    let id = selection.0.as_deref().context("component is required")?;
    let expected = selection.1.context("expected version is required")?;
    let action = check.selected(&plan, (id, &expected))?;
    if command == "cache-update" {
        return check.cache(action);
    }
    if layout.pending_transaction().exists() {
        bail!("已有安装事务等待完成，请稍后重试")
    }
    let transaction = check.prepare(plan, id)?;
    super::commit_locked(layout, Some(&transaction))
}

struct Check<'a> {
    layout: &'a Layout,
    client: &'a FusionClient,
    request: &'a ResolveRequest,
    current: &'a EnvironmentSnapshot,
}

impl Check<'_> {
    fn selected<'a>(
        &self,
        plan: &'a EnvironmentPlan,
        (id, expected): (&str, &str),
    ) -> Result<&'a EnvironmentAction> {
        let action = plan
            .actions
            .iter()
            .find(|item| item.component_id == id)
            .context("组件没有可用版本")?;
        super::validate_action(action)?;
        if action.version != expected || !self.updatable(action) {
            bail!("组件版本已变化，请重新检查")
        }
        Ok(action)
    }

    fn updatable(&self, action: &EnvironmentAction) -> bool {
        action.action == "update"
            && self.request.inventory.iter().any(|item| {
                item.component_key == action.component_id
                    && item.active
                    && item.healthy
                    && !item.pinned
                    && item.current_version != action.version
            })
    }

    fn report(&self, plan: &EnvironmentPlan) -> Result<()> {
        let mut items = Vec::new();
        for action in &plan.actions {
            super::validate_action(action)?;
            items.push(json!({
                "id": action.component_id, "version": action.version,
                "update": self.updatable(action), "optional": action.optional,
            }));
        }
        println!("IYW_UPDATES={}", serde_json::to_string(&items)?);
        Ok(())
    }

    fn cache(&self, action: &EnvironmentAction) -> Result<()> {
        let root = self.layout.runtime.join("cache/downloads");
        crate::download::ensure_cached(
            self.client.http(),
            &root,
            &action.artifact,
            &action.component_id,
        )?;
        Ok(())
    }

    fn prepare(&self, mut plan: EnvironmentPlan, id: &str) -> Result<String> {
        // 单项更新不得悄悄丢弃其他已安装组件，也不补装未选择的可选项。
        let local = &self.current.components;
        plan.actions
            .retain(|a| local.iter().any(|item| item.component_id == a.component_id));
        if local.iter().any(|item| {
            !plan
                .actions
                .iter()
                .any(|a| a.component_id == item.component_id)
        }) {
            bail!("环境计划不完整，请改用运行环境修复")
        }
        let (_, _, platform) = platform();
        let selected = [id.to_string()];
        let transaction = uuid::Uuid::new_v4().simple().to_string();
        let context = super::preparation::Context {
            layout: self.layout,
            client: self.client,
            transaction: &transaction,
            platform: &platform,
            current: Some(self.current),
            inventory: &self.request.inventory,
            repair_components: Some(&selected),
        };
        let state = context.prepare(plan)?;
        if state.components.len() != local.len()
            || !state
                .components
                .iter()
                .any(|item| item.staged && item.component.component_id == id)
        {
            bail!("目标组件未准备好，已保留原运行环境")
        }
        let path = self
            .layout
            .transaction_dir(&transaction)?
            .join("prepared.json");
        inventory::write_json(&path, &state)?;
        Ok(transaction)
    }
}
