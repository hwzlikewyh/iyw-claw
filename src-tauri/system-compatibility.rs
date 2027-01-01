//! 主程序使用的系统事实基线。安装向导在 `iyw-claw-installer` 维护自己的一份，变更时需同步核对。

pub const MACOS_BASELINE: &str = "11.0";
pub const MACOS_LEGACY_BASELINE: &str = "13.5";
pub const BASIC_GIT_ENTRYPOINT: &str = "git-basic";
const GIT_EXTRAS_MINIMUM: [u32; 3] = [12, 0, 0];

pub fn version_parts(value: &str) -> Result<[u32; 3], String> {
    let mut result = [0; 3];
    let parts: Vec<_> = value.split('.').collect();
    if !(2..=3).contains(&parts.len()) {
        return Err("系统版本格式无效".into());
    }
    for (index, part) in parts.into_iter().enumerate() {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err("系统版本格式无效".into());
        }
        result[index] = part.parse().map_err(|_| "系统版本超出有效范围")?;
    }
    Ok(result)
}

pub fn current_version() -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        static VERSION: std::sync::OnceLock<Result<String, String>> = std::sync::OnceLock::new();
        return VERSION.get_or_init(read_macos_version).clone().map(Some);
    }
    #[cfg(not(target_os = "macos"))]
    Ok(None)
}

#[cfg(target_os = "macos")]
fn read_macos_version() -> Result<String, String> {
    let output = std::process::Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .env("SYSTEM_VERSION_COMPAT", "0")
        .output()
        .map_err(|error| format!("读取 macOS 产品版本失败：{error}"))?;
    if !output.status.success() {
        return Err("读取 macOS 产品版本失败".into());
    }
    let version = String::from_utf8(output.stdout)
        .map_err(|_| "macOS 产品版本编码无效")?
        .trim()
        .to_string();
    version_parts(&version)?;
    Ok(version)
}

pub fn require_macos(minimum: &str) -> Result<(), String> {
    let Some(current) = current_version()? else {
        return Ok(());
    };
    let minimum = if minimum.is_empty() {
        MACOS_LEGACY_BASELINE
    } else {
        minimum
    };
    if version_parts(&current)? < version_parts(minimum)? {
        return Err(format!(
            "当前 macOS {current} 不满足此组件要求的 macOS {minimum}+"
        ));
    }
    Ok(())
}

pub fn node_minimum(version: &str) -> &'static str {
    match version.split('.').next() {
        Some("20" | "22") => MACOS_BASELINE,
        _ => MACOS_LEGACY_BASELINE,
    }
}

pub fn node_requirement_minimum(version: &str) -> &'static str {
    if version_parts(version).is_ok_and(|parts| parts[0] <= 22) {
        MACOS_BASELINE
    } else {
        MACOS_LEGACY_BASELINE
    }
}

pub fn require_component(component: &str, version: &str, minimum: &str) -> Result<(), String> {
    require_macos(minimum)?;
    if component == "node" {
        require_macos(node_minimum(version))?;
    }
    Ok(())
}

pub fn basic_git_only() -> Result<bool, String> {
    current_version()?
        .map(|version| version_parts(&version).map(|parts| parts < GIT_EXTRAS_MINIMUM))
        .unwrap_or(Ok(false))
}

pub fn require_git_profile(component: &str, basic: bool) -> Result<(), String> {
    if component == "git" && basic != basic_git_only()? {
        return Err("Git 安装模式与当前系统不匹配，请修复运行环境".into());
    }
    Ok(())
}
