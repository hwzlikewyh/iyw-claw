use super::{stale, Device, Host, Inventory, Item, Kind, Target};
use crate::app_error::AppCommandError;
use crate::computer::driver::{DRIVER_COMMAND as DRIVER, DRIVER_VERSION};
use crate::managed_environment::{
    self as managed,
    updates::{self, Binding},
};

const BASIC: [&str; 3] = ["node", "git", "uv"];
const BROWSER: [&str; 2] = ["chromix", "agent-browser"];

fn device() -> Device {
    let os = crate::distribution_platform::TARGET;
    Device {
        os,
        arch: if cfg!(target_arch = "x86") {
            "i686"
        } else {
            std::env::consts::ARCH
        },
        system_version: crate::system_compatibility::current_version()
            .ok()
            .flatten(),
        managed: updates::available() && os != "windows7",
        app_update: super::app_update_supported(),
    }
}

fn kind(id: &str) -> Option<Kind> {
    if BASIC.contains(&id) || id == "environment" {
        return Some(Kind::Environment);
    }
    if BROWSER.contains(&id) || id == DRIVER && crate::computer::bootstrap::runtime_supported() {
        return Some(Kind::Component);
    }
    None
}

async fn report() -> Result<managed::ManagedEnvironmentStatusReport, AppCommandError> {
    tokio::task::spawn_blocking(managed::init_status_report)
        .await
        .map_err(|_| AppCommandError::io_error("运行环境检测失败"))
}

fn component(target: Target, healthy: bool, binding: Option<&Binding>) -> Item {
    if target.id == DRIVER {
        return driver_item(target, healthy, binding);
    }
    let mut item = Item::new(
        target,
        String::new(),
        if healthy { "ready" } else { "repair" },
    );
    let Some(binding) = binding else {
        return item;
    };
    if healthy && binding.update && super::newer(&item.target.installed, &binding.version) {
        item.status = "available";
        item.can_download = true;
    }
    item
}

fn driver_item(mut target: Target, healthy: bool, binding: Option<&Binding>) -> Item {
    // 健康的旧文件可作为升级起点，只有本应用认可的版本可以启动。
    if healthy && target.installed == DRIVER_VERSION {
        target.version.clear();
        return Item::new(target, String::new(), "ready");
    }
    let mut item = Item::new(target, String::new(), "unavailable");
    let Some(binding) = binding else {
        return item;
    };
    if binding.version != DRIVER_VERSION {
        item.status = "incompatible";
        item.note = Some(DRIVER_VERSION.to_owned());
        return item;
    }
    if !binding.compatible {
        return item;
    }
    if healthy && binding.update && super::newer(&item.target.installed, DRIVER_VERSION) {
        item.status = "available";
        item.can_download = true;
    } else if !healthy && binding.install && binding.optional {
        item.status = "optional";
    } else if !healthy {
        item.status = "repair";
    }
    item
}

fn office() -> Item {
    Item::new(
        Target {
            kind: Kind::Component,
            id: "office".into(),
            installed: crate::office_embedded::VERSION.into(),
            version: String::new(),
        },
        String::new(),
        "ready",
    )
}

pub(super) async fn inventory() -> Result<Inventory, AppCommandError> {
    let info = device();
    let managed = info.managed;
    let mut result = Inventory {
        device: Some(info),
        items: vec![office()],
        ..Default::default()
    };
    if !managed {
        return Ok(result);
    }
    let _writer = managed::lock_writer().await;
    let report = report().await?;
    let bindings = updates::bindings().await.unwrap_or_else(|error| {
        tracing::warn!(code=?error.code, "[update-center] could not check component versions");
        result.incomplete = true;
        Vec::new()
    });
    for local in report.components {
        let Some(kind) = kind(&local.component_id) else {
            continue;
        };
        let binding = bindings.iter().find(|b| b.id == local.component_id);
        let version = binding.map(|b| b.version.clone()).unwrap_or_default();
        let installed = if local.installed {
            local.version
        } else {
            String::new()
        };
        let target = Target {
            kind,
            id: local.component_id,
            installed,
            version,
        };
        result
            .items
            .push(component(target, local.active && local.installed, binding));
    }
    Ok(result)
}

pub(super) async fn operate(
    host: &Host<'_>,
    target: &Target,
    prepare_only: bool,
) -> Result<String, AppCommandError> {
    if !device().managed || kind(&target.id) != Some(target.kind) || target.id == "environment" {
        return Err(stale());
    }
    if target.id == DRIVER && target.version != DRIVER_VERSION {
        return Err(stale());
    }
    if !super::newer(&target.installed, &target.version) {
        return Err(stale());
    }
    if !prepare_only
        && !host
            .manager
            .is_globally_idle(std::time::Duration::ZERO)
            .await
    {
        return Err(AppCommandError::already_exists(
            "请等待智能体任务结束后再更新运行环境",
        ));
    }
    let _storage = crate::acp::agent_storage_work::begin_agent_storage_read().await;
    let _writer = managed::lock_writer().await;
    if !matches_current(target, &target.installed).await? {
        return Err(stale());
    }
    updates::update(target, prepare_only).await?;
    if prepare_only {
        return Ok("downloaded".into());
    }
    if !matches_current(target, &target.version).await? {
        return Err(stale());
    }
    Ok("active".into())
}

async fn matches_current(target: &Target, version: &str) -> Result<bool, AppCommandError> {
    Ok(report()
        .await?
        .components
        .iter()
        .any(|c| c.component_id == target.id && c.active && c.installed && c.version == version))
}
