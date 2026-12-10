// 同一份映射用于统一向导的 ZIP 和兼容安装包。
export function gpuiWindowsResources() {
  if (process.env.IYW_CLAW_GPUI_PACKAGE !== "1") return {}
  return {
    "binaries/gpui/iyw-gpui-desktop.exe": "iyw-gpui-desktop.exe",
    "binaries/gpui/iyw-claw-server.exe": "iyw-claw-server.exe",
    "binaries/gpui/iyw-computer-helper.exe": "iyw-computer-helper.exe",
    "binaries/gpui/start-workspace.ps1": "start-workspace.ps1",
    "binaries/gpui/workspace-secret.ps1": "workspace-secret.ps1",
    "../out/": "out/",
  }
}
