# 原助理 GPUI 工作台

独立开发分支 `feat/gpui-desktop` 使用 GPUI Kit 1.1.0 和 gpui-webview 1.1.0。默认入口打开真实工作台，连接同一版 Rust server-runtime。原生部分包括侧栏、欢迎输入、聊天历史、基础文件预览和部分 Dialog。能力市场、定时任务、知识库、完整设置和复杂文件查看器按需加载同版 Web 页面。工作台使用独立的数据目录，界面退出时后台服务继续运行。

[原生账户验收](../docs/gpui-migration/account-parity.md)包含启动门禁、二维码、原生滑块、资料回显与帧间隔测量。从左下角账户菜单打开原生会话管理器，也可在项目行菜单打开该项目及其工作树的会话。长会话滚动、管理器和筛选的[逐页验收记录](../docs/gpui-migration/screen-parity.md)随分支更新。

## 运行工作台

Windows x64 需要兼容的图形驱动，打开网页面板时需要 WebView2 Runtime。在工作树根目录导出 Web 前端并构建 GPUI 程序。启动器支持评测包的同目录布局，也能查找本工作树的 `out`、`desktop-gpui/target/workspace/release` 和 `desktop-gpui/target/release`。后端在其他构建目录时，首次启动传入对应路径。

```powershell
pnpm run build
cargo +1.100.1 build --release --locked --manifest-path desktop-gpui/Cargo.toml --target-dir desktop-gpui/target/workspace
.\desktop-gpui\start-workspace.ps1 -ServerPath 'X:\path\to\iyw-claw-server.exe'
```

程序再次启动时会检查已记录后端的身份和本机端口，以当前 Windows 用户解密凭据。直接双击源码构建的 exe 会缺少连接凭据。打开本地文件或运行固定回放也可从命令行进入相应模式。

```powershell
.\desktop-gpui\target\workspace\release\iyw-gpui-desktop.exe --replay
```

工作树启动器在没有指定服务时，也会查找 `desktop-gpui/target/workspace/release/iyw-claw-server.exe`。工作树的 `data/managed-environment` 中存在已激活的受管清单时，工作台使用该独立目录检测和修复组件。不同版本的工作树和安装版可各自使用匹配的受管清单。

Windows 的简单静态 HTML 优先用 GPUI 原生阅读。带样式的报告可以在资源卡片右键菜单、成果预览或工作区目录的标题栏切换到「原生阅读」，支持正文、表格标题和内嵌图片。需要原始排版或交互时，使用「按原版预览」。独立文件入口只读静态内容。浏览器新标签页由 GPUI 绘制，首次导航才创建网页控件。

浏览器默认使用系统 WebView。在「设置 → 常规 → 浏览器」可以检测完整内核、按需安装或修复，并选择用户与 Agent 共用的内核。切换时会保留正在使用的标签和任务。Windows 工作树要使用修复入口，请将同版本的环境维护程序 `iyw-environment.exe` 放在独立服务的同一目录。GPUI 打包脚本从该目录读取维护程序，Chromix 和控制器继续通过受管渠道按需取得。

当前动效根据 0.1.360 的组件及实际调用路径核对。界面已覆盖的状态、实窗取帧记录与待验证项见[动效对照](../docs/gpui-migration/motion-parity.md)。完整产品范围见[迁移计划](../docs/plans/2026-11-21-gpui-desktop-migration.md)。

## 对比两种 GPUI 后端的回放构建

此部分供内部评估使用。用户统一通过“原助理 GPUI 工作台”启动。当前选用官方 GPUI 0.3.0。后续按兼容性、显示保真、帧间隔、CPU 和内存重新评估，并更新统一入口。

在此工作树根目录执行，使用独立的 Cargo manifest 和 lockfile。本次构建使用 Rust 1.100.1，默认后端为官方 GPUI 0.3.0，Fast 对照版使用 gpui-fast 0.1.24。两种构建的输出文件同名，需要对照时先复制第一份。

```powershell
cargo +1.100.1 build --release --locked --manifest-path desktop-gpui/Cargo.toml
Copy-Item desktop-gpui/target/release/iyw-gpui-desktop.exe desktop-gpui/target/iyw-gpui-desktop-default.exe
cargo +1.100.1 build --release --locked --features gpui-fast --manifest-path desktop-gpui/Cargo.toml
```

## 在低配机上采样

从评测包目录运行以下命令。首轮用于预热。对比时保证两次窗口大小、DPI、后台负载和输入一致。在同一时刻只运行待测版本，交替顺序重复 5 轮。记录 Windows 版本、内存、GPU 与驱动。若要采已运行的原助理，传入其主进程 PID 即可。

```powershell
$native = Start-Process .\iyw-gpui-desktop.exe -ArgumentList --replay -PassThru
.\measure-windows.ps1 -RootProcessId $native.Id -Seconds 60 | Export-Csv native.csv -NoTypeInformation
```

1. 采纯原生启动和「回放」。同时输入中文、选词、选中复制、向上滚动，记录是否有跳动或误操作。
2. 打开一个静态 HTML，确认出现正文；点设置，切换淡入，关闭后检查网页恢复。关闭预览，留出 60 秒观察 WebView2 数量与私有内存。
3. 用相同数据反复开关 20 次，再做 30 分钟长会话。对照完整 0.1.359 时记录同一套操作、模型、历史与工具状态。完整客户端和仅含一个原生窗口的进程总量分别标记。

采样脚本枚举目标 PID 的活动后代。PrivateMiB 为这些进程的私有提交量之和。LiveProcessCpuSeconds 为当次仍存活的进程自启动以来累计的 CPU 秒数，进程退出时该值可能下降。共享或已脱离进程树的浏览器运行时需单列。首字、帧呈现间隔和输入延迟需另外采集。

## 2026-11-21 固定回放的本机结果

Windows 11、约 32 GB 内存、GTX 1660 Ti，Rust 1.99.1，优化构建。两种后端在同机打开相同的 1000 × 700 窗口，启动后通过 Windows UI 自动化定位回放按钮，以按钮从运行中回到可回放作为结束。约每 250 ms 读主进程私有提交，以下峰值为采样峰值。CPU 是主进程整个回放期间的累计 CPU 时间差。每轮交替先后顺序。

| 轮次 | 默认 CPU 秒 | Fast CPU 秒 | 默认峰值 MiB | Fast 峰值 MiB |
| --- | ---: | ---: | ---: | ---: |
| 1 | 1.891 | 1.406 | 115.9 | 121.3 |
| 2 | 1.594 | 1.578 | 116.0 | 118.9 |
| 3 | 1.375 | 1.406 | 115.9 | 119.2 |
| 4 | 1.797 | 1.516 | 115.9 | 118.4 |
| 5 | 1.391 | 1.938 | 115.9 | 118.7 |
| 中位数 | 1.594 | 1.516 | 115.9 | 118.9 |

本机回放两种后端的中位耗时分别约 11.96 秒和 11.97 秒，受输入节奏限制。Fast 的 CPU 优势小于单轮间波动，默认后端的峰值内存较低，当前保留默认选择。

另一次工况中，默认后端打开仓库的静态 HTML 后，从辅助功能树读取到了文件标题和正文。打开设置后网页从可访问内容中消失，关闭设置后恢复。HTML 打开时进程树有 6 个 WebView2 进程，私有提交量共 245.2 MiB；关闭预览约 4 秒后有 0 个 WebView2，私有提交量共 84.3 MiB。完整产品、低配机、真实 Agent 和长时间使用仍需独立采样。
