//! 对已核验的官方 Git 归档在受管暂存目录内生成 macOS 11 基础模式。
use std::{fs, path::Path};

use anyhow::{bail, Context, Result};

use crate::{model::EnvironmentAction, system_compatibility};

pub const PROFILE_FILE: &str = "git-basic-profile.txt";
const UNSUPPORTED_HELPERS: &[&str] = &[
    "git-lfs",
    "git-credential-manager",
    "git-credential-manager-core",
];
const SHIM: &str = "#!/bin/sh\nprintf '%s\\n' '当前 macOS 仅提供基础 Git；Git LFS 和内置凭据管理器需要 macOS 12 或更高版本。' >&2\nexit 1\n";

pub fn prepare(action: &EnvironmentAction, root: &Path) -> Result<()> {
    if action.component_id != "git"
        || !system_compatibility::basic_git_only().map_err(anyhow::Error::msg)?
    {
        return Ok(());
    }
    require_audited(action)?;
    let directory = root.join("libexec/git-core");
    if !root.join("bin/git").is_file() || fs::symlink_metadata(&directory)?.file_type().is_symlink()
    {
        bail!("macOS 基础 Git 归档布局无效");
    }
    remove_extensions(&directory)?;
    for name in UNSUPPORTED_HELPERS {
        let path = directory.join(name);
        fs::write(&path, SHIM).context("写入 Git 不支持功能的提示入口失败")?;
        executable(&path)?;
    }
    fs::write(root.join(PROFILE_FILE), "macos-basic-git-v1\n")?;
    eprintln!(
        "environment Git: macOS basic mode prepared; LFS and bundled credential manager disabled"
    );
    Ok(())
}

fn require_audited(action: &EnvironmentAction) -> Result<()> {
    let known = matches!(
        action.artifact.sha256.as_str(),
        "ae6686718aa34f4140424db16b92a47dcffd6d1f312eb8b5f3b267f7404e2680"
            | "f9dc64635a5b62fbd7ad95db73268bbb8912255ac516d65d37bf7af22fcb8ffe"
    );
    if action.version != "2.53.0+dugite.4" || !known {
        bail!("此 Git 归档尚未验证可在 macOS 11 提供基础功能");
    }
    Ok(())
}

fn remove_extensions(directory: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(directory).follow_links(false) {
        let entry = entry.context("读取 Git 暂存目录失败")?;
        if !entry.file_type().is_file() && !entry.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if unsupported_file(&name) {
            fs::remove_file(entry.path()).context("移除不兼容的 Git 附加运行文件失败")?;
        }
    }
    Ok(())
}

fn unsupported_file(name: &str) -> bool {
    UNSUPPORTED_HELPERS.contains(&name)
        || name == "createdump"
        || name.ends_with(".dll")
        || name.ends_with(".pdb")
        || name.ends_with(".deps.json")
        || name.ends_with(".runtimeconfig.json")
        || (name.starts_with("libSystem.") && name.ends_with(".dylib"))
        || matches!(
            name,
            "libcoreclr.dylib"
                | "libclrgc.dylib"
                | "libclrgcexp.dylib"
                | "libclrjit.dylib"
                | "libmscordaccore.dylib"
                | "libmscordbi.dylib"
                | "libhostfxr.dylib"
                | "libhostpolicy.dylib"
        )
}

fn executable(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        const EXECUTABLE_MODE: u32 = 0o755;
        fs::set_permissions(path, fs::Permissions::from_mode(EXECUTABLE_MODE))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
