//! 更新检查和预下载不创建激活事务。安装只能使用当前应用、系统和架构的绑定。
use super::{inventory, platform, FusionClient, Layout, ResolveRequest};
use crate::computer_driver;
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

// 只为即将安装的版本补齐基础组件缓存，不创建事务、不修改当前环境清单。
pub fn cache_release(version: &str) -> Result<()> {
    const REQUIRED: [&str; 3] = ["node", "git", "uv"];
    const MAX_PRESET_BYTES: u64 = 4 * 1024 * 1024 * 1024;
    let layout = Layout::resolve()?;
    layout.ensure()?;
    let _lock = super::environment_lock(&layout)?;
    if layout.pending_transaction().exists() || platform().0 == "windows7" {
        return Ok(());
    }
    let current = inventory::load_current(&layout)?;
    let inventory = inventory::installation_inventory(&layout, current.as_ref(), false);
    let request = request(&layout, version, inventory)?;
    let client = FusionClient::new()?;
    let plan = client.resolve(&request)?;
    super::validate_plan(&plan, &request)?;
    let mut pending = Vec::new();
    let mut digests = std::collections::BTreeSet::new();
    for id in REQUIRED {
        let mut matches = plan.actions.iter().filter(|item| item.component_id == id);
        let action = matches
            .next()
            .context("missing required environment component")?;
        super::validate_action(action)?;
        if matches.next().is_some() || action.artifact.size_bytes > MAX_PRESET_BYTES {
            bail!("invalid environment component: {id}")
        }
        if action.action != "keep" && digests.insert(&action.artifact.sha256) {
            pending.push(action);
        }
    }
    cache_presets(&client, &layout.runtime.join("cache/downloads"), pending)
}

// 最多两路，较大的包单独传输。持有环境锁直到两路都结束，向导接手时只补缺项。
fn cache_presets(
    client: &FusionClient,
    root: &std::path::Path,
    mut pending: Vec<&EnvironmentAction>,
) -> Result<()> {
    pending.sort_by_key(|item| std::cmp::Reverse(item.artifact.size_bytes));
    let cache = |item: &EnvironmentAction| {
        crate::download::ensure_cached(client.http(), root, &item.artifact, &item.component_id)
            .map(|_| ())
    };
    if pending.len() < 2 {
        return pending.into_iter().try_for_each(cache);
    }
    std::thread::scope(|scope| {
        let largest = scope.spawn(|| cache(pending[0]));
        let others = pending[1..].iter().copied().try_for_each(cache);
        largest
            .join()
            .map_err(|_| anyhow::anyhow!("environment download worker failed"))??;
        others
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
    if matches!(command, "apply-update" | "install-computer-driver") {
        crate::activation_journal::recover(&layout, None)?;
    }
    let current = inventory::load_current(&layout)?.context("请先修复运行环境")?;
    let inventory = if command == "install-computer-driver" {
        let selected = [computer_driver::ID.to_owned()];
        inventory::selected_installation_inventory(&layout, Some(&current), &selected)
    } else {
        inventory::installation_inventory(&layout, Some(&current), false)
    };
    let request = request(&layout, version, inventory)?;
    if current.target != request.target
        || current.arch != request.arch
        || current.pc_version != version
    {
        bail!("环境清单与当前应用不匹配，请先修复运行环境")
    }
    let client = FusionClient::new()?;
    let mut plan = client.resolve(&request)?;
    super::validate_plan(&plan, &request)?;
    plan.actions
        .retain(|a| !matches!(a.component_id.as_str(), "agent-reach" | "opencli"));
    crate::browser_selection::apply(&mut plan, &layout, Some(&current), None)?;
    let check = Check {
        layout: &layout,
        client: &client,
        request: &request,
        current: &current,
    };
    if let Some(transaction) = check.execute(plan, command, selection)? {
        super::commit_locked(layout, Some(&transaction))?;
    }
    Ok(())
}

struct Check<'a> {
    layout: &'a Layout,
    client: &'a FusionClient,
    request: &'a ResolveRequest,
    current: &'a EnvironmentSnapshot,
}

impl Check<'_> {
    fn execute(
        &self,
        plan: EnvironmentPlan,
        command: &str,
        selection: (Option<String>, Option<String>),
    ) -> Result<Option<String>> {
        if command == "check-updates" {
            self.report(&plan)?;
            return Ok(None);
        }
        let id = if command == "install-computer-driver" {
            if self.driver_ready(&plan)? {
                return Ok(None);
            }
            computer_driver::ID
        } else {
            let id = selection.0.as_deref().context("component is required")?;
            let expected = selection.1.context("expected version is required")?;
            let action = self.selected(&plan, (id, &expected))?;
            if command == "cache-update" {
                self.cache(action)?;
                return Ok(None);
            }
            id
        };
        if self.layout.pending_transaction().exists() {
            bail!("已有安装事务等待完成，请稍后重试")
        }
        self.prepare(plan, id).map(Some)
    }

    fn driver_ready(&self, plan: &EnvironmentPlan) -> Result<bool> {
        let action = plan
            .actions
            .iter()
            .find(|item| item.component_id == computer_driver::ID)
            .context("当前应用尚未绑定电脑操作驱动，请检查应用更新")?;
        super::validate_action(action)?;
        computer_driver::validate(action)?;
        Ok(self.request.inventory.iter().any(|entry| {
            entry.component_key == computer_driver::ID
                && entry.active
                && entry.healthy
                && entry.current_version == action.version
                && entry.sha256 == action.artifact.sha256
        }))
    }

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
            && computer_driver::compatible(action)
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
                "install": action.action == "install",
                "compatible": computer_driver::compatible(action),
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
        plan.actions.retain(|a| {
            a.component_id == id || local.iter().any(|item| item.component_id == a.component_id)
        });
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
        crate::progress::plan(&plan.actions);
        let installing = !local.iter().any(|item| item.component_id == id);
        let expected_count = local.len() + usize::from(installing);
        let state = context.prepare(plan)?;
        if state.components.len() != expected_count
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
