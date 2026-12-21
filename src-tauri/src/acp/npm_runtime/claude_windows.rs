use super::{
    npm_dependency_file, npm_package_dir, npm_package_name_from_spec, registry, AgentType,
};
use serde_json::Value;
use std::path::Path;

const SDK: &str = "@anthropic-ai/claude-agent-sdk";
const NATIVE: &str = "@anthropic-ai/claude-agent-sdk-win32-x64";

fn manifest(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

// 启动脚本和平台包清单都可能还在，但实际可执行文件已缺失。
// 与适配器一致，从 SDK 所在目录解析平台包，兼容嵌套安装及依赖提升。
pub(super) fn native_cli_present(prefix: &Path) -> bool {
    let meta = registry::get_agent_meta(AgentType::ClaudeCode);
    let registry::AgentDistribution::Npx { package, .. } = meta.distribution else {
        return false;
    };
    let Some(adapter) = npm_package_name_from_spec(package) else {
        return false;
    };
    let adapter = npm_package_dir(prefix, adapter);
    let Some(path) = npm_dependency_file(prefix, &adapter, &format!("{SDK}/package.json")) else {
        return manifest(&adapter.join("package.json"))
            .is_some_and(|m| m["dependencies"][SDK].is_null());
    };
    let Some(sdk) = manifest(&path) else {
        return false;
    };
    // 旧版 SDK 不依赖独立平台包。
    if sdk["optionalDependencies"][NATIVE].is_null() {
        return true;
    }
    path.parent()
        .and_then(|dir| npm_dependency_file(prefix, dir, &format!("{NATIVE}/claude.exe")))
        .and_then(|file| file.metadata().ok())
        .is_some_and(|metadata| metadata.len() > 0)
}
