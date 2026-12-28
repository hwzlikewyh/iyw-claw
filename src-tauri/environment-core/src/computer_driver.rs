use anyhow::{bail, Context, Result};
use chrono::Utc;
use fs2::FileExt;

use crate::{
    inventory,
    model::{EnvironmentAction, InstalledComponent},
    paths::{from_slash, Layout},
};

#[path = "driver_release.rs"]
mod release;
pub use release::DRIVER_COMMAND as ID;

fn artifact() -> Option<&'static release::DriverArtifact> {
    let (_, _, platform) = crate::paths::platform();
    release::DRIVER_ARTIFACTS
        .iter()
        .find(|item| item.platform == platform)
}

// 检查时仍返回不兼容版本供用户查看，下载和激活只接受本应用审核过的归档。
pub fn compatible(action: &EnvironmentAction) -> bool {
    if action.component_id != ID {
        return true;
    }
    artifact().is_some_and(|pin| {
        let kind = if pin.url.ends_with(".zip") {
            "zip"
        } else {
            "tar_gz"
        };
        action.version == release::DRIVER_VERSION
            && action.artifact.sha256 == pin.archive_sha256
            && action.artifact.package_kind == kind
    })
}

pub fn validate(action: &EnvironmentAction) -> Result<()> {
    if !compatible(action) {
        bail!("cua-driver 分发版本或归档与当前应用不匹配，请检查环境绑定")
    }
    Ok(())
}

// 旧版库存可以参与升级。新制品及已标为本版的入口记录必须匹配固定摘要。
pub fn validate_record(component: &InstalledComponent, staged: bool) -> Result<()> {
    if component.component_id != ID || (!staged && component.version != release::DRIVER_VERSION) {
        return Ok(());
    }
    let pin = artifact().context("当前平台不支持 cua-driver")?;
    let path = component
        .entrypoints
        .get(ID)
        .context("缺少 cua-driver 入口")?;
    let entry = component.files.iter().find(|file| file.path == *path);
    if component.version != release::DRIVER_VERSION
        || component.artifact_sha256 != pin.archive_sha256
        || !entry.is_some_and(|file| {
            file.link_target.is_none() && file.sha256 == pin.executable_sha256
        })
    {
        bail!("cua-driver 安装记录与当前应用的固定版本或摘要不匹配")
    }
    Ok(())
}

/// 先发布新清单再清理组件；写清单失败时不会破坏现有驱动。
pub fn remove() -> Result<()> {
    let layout = Layout::resolve()?;
    layout.ensure()?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(layout.runtime.join(".environment-writer.lock"))?;
    lock.lock_exclusive()?;
    let Some(mut snapshot) = inventory::load_current(&layout)? else {
        return Ok(());
    };
    let removed = snapshot
        .components
        .iter()
        .filter(|c| c.component_id == "cua-driver")
        .map(|c| from_slash(&layout.root, &c.relative_path))
        .collect::<Result<Vec<_>>>()?;
    if removed.is_empty() {
        return Ok(());
    }
    snapshot
        .components
        .retain(|c| c.component_id != "cua-driver");
    snapshot.generation = uuid::Uuid::new_v4().simple().to_string();
    snapshot.created_at = Utc::now().to_rfc3339();
    let generation = layout
        .inventory
        .join("environments")
        .join(format!("{}.json", snapshot.generation));
    inventory::write_json(&generation, &snapshot)?;
    inventory::write_json(&layout.current_snapshot(), &snapshot)?;
    for path in removed {
        // 清单只决定组件身份，删除范围仍受固定受管目录约束。
        if path.starts_with(layout.runtime.join("cua-driver")) && path.is_dir() {
            std::fs::remove_dir_all(&path).context("清理受管 cua-driver 失败")?;
        }
    }
    crate::download::emit("cua-driver", "committed", 0, 0);
    Ok(())
}
