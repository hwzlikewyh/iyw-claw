use std::path::PathBuf;

#[cfg(test)]
#[path = "location_tests.rs"]
mod tests;

pub(super) fn root() -> PathBuf {
    #[cfg(debug_assertions)]
    if let Some(root) = std::env::var_os("IYW_CLAW_ENVIRONMENT_TEST_ROOT") {
        return PathBuf::from(root);
    }
    // GPUI 工作树和安装版可能运行不同的发布版本，隔离清单必须与修复程序使用同一根目录。
    #[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
    if crate::browser::agent_runtime_available() {
        if let Some(root) = workspace_environment() {
            return root;
        }
    }
    crate::paths::iyw_claw_user_dir()
}

#[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
fn workspace_environment() -> Option<PathBuf> {
    let data = PathBuf::from(std::env::var_os("IYW_CLAW_DATA_DIR")?);
    let root = PathBuf::from(std::env::var_os("IYW_CLAW_BRAND_HOME")?);
    (data.is_absolute() && root == data.join("managed-environment")).then_some(root)
}

pub(super) fn version() -> Result<String, String> {
    #[cfg(debug_assertions)]
    if let Ok(version) = std::env::var("IYW_CLAW_ENVIRONMENT_PREVIEW_VERSION") {
        let root = root();
        let user_root = crate::paths::iyw_claw_user_dir();
        let canonical_roots_match = matches!(
            (root.canonicalize().ok(), user_root.canonicalize().ok()),
            (Some(root), Some(user_root)) if root == user_root
        );
        if !root.is_absolute()
            || root == user_root
            || canonical_roots_match
            || semver::Version::parse(&version).is_err()
        {
            return Err("预览环境必须使用独立目录和有效的已发布版本".into());
        }
        return Ok(version);
    }
    Ok(env!("CARGO_PKG_VERSION").to_string())
}
