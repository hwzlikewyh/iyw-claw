# 自动构建和 Fusion 灰度发布

在 PowerShell 中运行，按提示输入版本号：

```powershell
.\scripts\release-desktop.ps1
```

也可以直接指定版本，或只做只读检查：

```powershell
.\scripts\release-desktop.ps1 -Version 0.1.195
.\scripts\release-desktop.ps1 -Version 0.1.195 -CheckOnly
```

示例版本号应替换为本次要发布的新版本。第一次使用前，必须先将这次脚本和工作流
改动合并推送到 GitHub `main`；脚本发布的是远程主分支，不会上传本地未提交代码。

## GitHub 发版

从默认分支手动运行 `Release`，输入不带 `v` 的版本号。正式流程和单独的 `Publish Fusion Release` 都使用仓库 Actions Secret `FUSION_RELEASE_TOKEN`，无需个人登录，也不读取管理令牌。两条流程使用同一专用凭证，原有安装器访问、更新签名和 Windows 硬件签名凭证仍需保留。

启用前先完成 Fusion 仓库 `docs/release-ci.md` 中的服务部署、Apollo 摘要配置和四条网关路由验证。令牌为 32 字节随机值的 64 位小写十六进制文本，未配置时发布会停止。GitHub 仓库 Secret 在任务入队时读取，更新后要重新派发。单独的制品发布还需要已有 Fusion 草稿 ID，凭证、版本、1% 策略和 GitHub 正式版的制品清单在下载前检查。

## 本地脚本前置条件

- Node.js 22 或以上，GitHub CLI 已通过 `gh auth login` 登录且有工作流和发布权限。
- 本机环境变量 `IYW_FUSION_ADMIN_TOKEN` 为有效的 Fusion 管理凭证。
- 原助理已登录；脚本优先读取 `.iyw-claw/iyw-account-token.json` 中的网关会话。
  也支持环境变量 `IYW_FUSION_GATEWAY_TOKEN`。
- Windows 签名 runner 在线、SafeNet 会话有效；仓库已有 `WINDOWS_SIGN_THUMBPRINT`
  变量和 Tauri 更新签名 Secrets。私钥只在签名 job 中使用，不下载到本地脚本。
- 本机下载使用 GitHub CLI 的现有代理环境；必要时先设置 `HTTPS_PROXY`。

脚本不会将凭证写入源码或发布记录。登录失效时会停止，重新登录后用相同版本号重跑。
`-CheckOnly` 只检查版本、权限、Fusion 登录和远程新流程是否存在，不创建发布。

## 预热与提前检查

1. `main` 上触发预热的推送会在临时 runner 内用同一版本脚本准备下一补丁版。例如当前为 `0.1.441` 时预热 `0.1.442`。不提交、不推送、不创建绑定或标签。指定其它版本仍可正常发布。
2. 前端构建、Linux 桌面 `cargo check`、Windows x64 和 macOS/Linux 双架构的准备工作并行执行。各端只在编译需要前端时等待同版本产物，成品保留三天。额外的 Linux 预热会增加 runner 使用量。
3. 正式发布先检查版本、标签、签名配置、统一安装器可用性及匹配源码的预热失败记录。准备绑定后并行校验各平台的 Fusion 环境计划，失败时停止其余请求。没有相同源码的成功记录时，Rust 检查与创建草稿、前端和原生构建并行。此时发现的错误可能已经生成版本提交和标签。
4. 相同触发提交和版本源码树的预热正在运行时，正式发布等待对应平台的产物。主线新建正式版时，如果当前提交没有预热，且仅修改发布调度或指定说明文档，可检查上一次完成的同版本预热。Rust 预检仍针对当前源码执行。前端下载校验 GitHub SHA-256。桌面成品还要匹配前端、资源、目标、工具链、镜像和编译选项，并验证文件摘要及架构。未命中时复用已验证的编译依赖，详见 [组件复用与排查](desktop-component-cache.md)。
5. 已匹配的预热编译失败会显示失败任务链接。修正源码后重新预热，临时基础设施故障可重新运行预热。各平台编译期间每 45 秒查看 Rust 检查结果，收到失败后停止自身编译，检查通过后停止轮询。即使轮询临时不可用，签名交接、打包与发布前仍要求检查通过。平台特有的链接、证书、安装和上传错误仍要在相应阶段验证。必选平台失败会取消同一构建矩阵中的其它任务，本地脚本会提前报告失败步骤。

## 自动流程

2026-11-19 起，后续发布关闭 Win7 双架构自动打包，仓库变量
`IYW_WIN7_RELEASE_ENABLED=false`。默认构建 Windows 10/11 x64、macOS 双架构和
Linux 双架构；缺少 Win7 制品不阻塞 Fusion 同步。已发布的 Win7 安装包仍保留。
已启动的旧工作流使用启动时的任务图，不为关闭 Win7 而重跑其他平台。

1. 校验版本和 Fusion 登录，拒绝覆盖同版本已有的非 1% 发布策略。
2. 调用 GitHub `Release` 工作流，所有平台共享同一份前端产物。内置运行时元数据验证、前端准备与创建草稿并行。
3. Windows x64 在 GitHub 托管机器编译；macOS 两架构与 Linux 同时构建。
   macOS ARM64 优先使用原生 `macos-15`。如果同提交、同版前端对应的 ARM64 预热经 GitHub 确认未取得执行机，正式构建直接在 `macos-15-intel` 上交叉编译同一 ARM64 目标。Intel 版仍使用 `macos-15-intel`。
   Linux ARM64 使用原生 ARM runner，五个平台都是必选项。Intel macOS
   安装验证在自身构建完成后启动，不等待其他平台。编译提速参数和权衡见
   [构建缓存与耗时](build-acceleration.md)。
   内置运行时随应用编译，组装前按源码和架构校验；macOS/Linux 使用 `tauri bundle` 组装，不再重复编译应用。
4. Windows 签名和重签并行下载草稿中的输入、准备打包工具。两项都成功且归档 SHA-256 匹配后才解包，继续核验版本、源码提交、架构、文件清单和逐文件摘要。硬件签名保持串行。x64 安装包签名和校验完成后，上传安装包与准备应用载荷可以并行。任一路失败都会阻断后续验收和发布。
5. 正式流程的 Windows x64 签名机上传安装包和应用载荷后，仅额外交接摘要清单。托管执行机从原草稿恢复两份文件，复核版本、来源、摘要、签名及包内主程序和星河元数据，再执行原有安装验收。候选版、Win7 与旧版验收制品沿用原路径。全部平台和安装验收通过后，生成并检查更新清单，清理临时资产并公开 GitHub 正式版。
6. 本地脚本在构建期间并行预取已上传且有配套签名的文件。GitHub 正式发布后按最终清单重新核对大小和摘要，随后直传 TOS。受保护的验签作业从 TOS 读取指定版本，校验实际字节和更新签名，输出签名回执。
7. 将回执按 `<制品ID>.json` 放入 `FUSION_RECEIPT_DIR` 指定的目录，再用相同版本运行本地脚本。发布脚本只向 Fusion 提交回执，所有已登记制品进入 `ready` 后才发布并核对更新接口。GitHub 的 `Publish Fusion Release` 工作流也能复用已由验签作业提交的回执。提示 `APP_RELEASE_MATRIX_INCOMPLETE` 时，可在草稿详情查看仍在等待验签的平台包。

安装包和最终记录保留在 `artifacts/release-<版本>/`，这个目录不进入 Git。
核验更新时，同平台复用查询结果。Windows 向导按独立安装器稳定目录比对，应用载荷仍按原桌面版本比对。
单独的 `Publish Fusion Release` 先核对 GitHub 正式清单与 Fusion 的已有制品，跳过已就绪且文件名、平台、大小和摘要一致的包。剩余制品最多两路上传，所有指定包与已登记制品都通过校验后才能发布。
脚本运行期间需要保持终端打开；关闭终端不会取消远程构建，但 Fusion 发布会等下次
用同一版本重跑继续。

## 1% 灰度

固定使用 `stable / optional / manual / 1%`，不设置强制更新阈值，不自动逐日扩大。
发布前后均核对 `rolloutBasisPoints=100`，不会把已有 100% 版本改成 1%。

灰度遵循 Fusion 现有规则：自动更新按安装 ID 分桶，手动检查更新可见性仍由服务端
现有逻辑决定。这次没有修改服务端选版逻辑。

## 重试

正式构建中，`confirm-macos-x64` 和 `confirm-macos-arm64` 与对应构建同时开始。每个任务在 Linux 上以只读权限观察最多 20 分钟，分配到执行机即结束观察。仅当原流程仍在运行、运行编号、提交及尝试编号匹配、GitHub 明确报告托管执行机未接单且没有运行任何步骤时，才允许相应架构的 `retry-macos-*` 在原流程补建一次。观察超时不会启动重复编译。

ARM64 补建切换到另一种宿主架构，仍生成 `aarch64-apple-darwin`。Intel 补建继续使用 Intel 机器。补建沿用原源码、原草稿、前端和签名配置。两个 Mac 目标都必须有成功结果，Intel 安装验收仍是发布条件。主动取消整次运行、已开始编译、签名失败或无法确认调度错误时不会自动补建。

排查 Fusion 上传问题时，用 `-CheckOnly` 核对登录和版本，再按已请求发布的版本查询原草稿及其制品。
生产环境的 `POST /admin/api/app-releases` 会立即留下版本记录；调试上传协议时使用本地测试环境。
恢复实际发布使用原草稿 ID 和对应的验证结果。

只有 Windows 封装或签名失败、应用编译已成功时，使用现有草稿与原 Release 运行编号：

```powershell
gh workflow run release-resign-windows.yml -R hwzlikewyh/iyw-claw --ref main -f version=0.1.340 -f build_run_id=43679471534
```

该流程校验原运行的固定源码、staging 摘要、版本和架构，只重新打包、签名和安装验收，
不重新编译应用。正式发布还要等待原 macOS 构建及安装检查成功。若当前构建尚未结束，
流程先等待原 Windows 构建结果；不启动第二轮编译。

若 Windows 已在恢复任务中签名成功、原 macOS ARM64 构建失败，可在同一工作流传入
`signed_run_id` 并选择 `repair_macos_arm64`。从 `main` 派发，沿用原版本和
`build_run_id`。恢复前核对标签源码、原草稿、前端及 Rust 检查、Linux 双架构与 Windows
构建结果。仅补建 ARM64，使用原生 `macos-15` 和原 Release 的前端制品，重验 Windows
全新及升级安装。补建通过且原 Intel Mac 构建和安装验证成功后才可公开发布。
若原 Release 的 Windows 签名和实际安装均已成功，补建 ARM64 时可将 `signed_run_id` 与 `build_run_id` 同设为原 Release 编号。此方式不允许同时刷新安装向导。仍会重新核验全新安装和升级安装。若原 ARM64 任务在 `macos-15` 未获分配且有 GitHub 明确的未接单注解，补建会在 `macos-15-intel` 上交叉编译相同 ARM64 目标。其他补建仍使用原生执行机。
macOS 预热编译时限为 240 分钟，ARM64 补建与正式 Release 的任务上限均为 360 分钟。

直接安装时，客户端先下载已签名的 `bootstrapper`，再由向导从 Fusion 获取应用 ZIP。
应用 ZIP 不含向导。NSIS 则将同一份向导解压到 `$PLUGINSDIR`，用于环境安装与后续修复。
正常发布与重新签名流程固定使用已发布的 `v0.2.32` 统一安装器，按发布目标核验安装能力、环境事务和签名。Windows 10/11 安装与 Win7 兼容构建分别核对各自的 NSIS 目标。
若向导修复了环境安装问题，须以原编译输入重新封装和签名。仅刷新独立向导会让 NSIS 保留旧副本。封装完成后，安装验收会比对 NSIS 内向导和独立向导的摘要。

Tauri 封装 NSIS 时将主 EXE 内的 `__TAURI_BUNDLE_TYPE_VAR_UNK` 改成 `__TAURI_BUNDLE_TYPE_VAR_NSS`。
必须启用打包器的 `signCommand` 回调，对改写后的 EXE 签名；仅在 bundle 前签名会得到
外层安装器签名有效、内层 EXE `HashMismatch` 的错误包。0.1.339 的已签名源文件与
安装包内 EXE 恰好相差这 3 个字节，本次据此修复；不得通过关闭内层验签绕过。
打包器恢复的原始签名 EXE 继续用于直接载荷 ZIP。

NSIS smoke 卸载使用 `_?=<已验证临时安装目录>` 原地运行，等待真实卸载完成，
之后才检查和清理临时目录。不能把卸载启动器退出当成卸载已经完成。

- 远程构建仍运行时直接跟进，不重复触发。
- 最近同版本工作流失败或被取消时，从远程主分支重新派发完整流程，重新核对草稿和源码，
  各平台统一使用新流程输出的 Release ID；编译缓存仍可复用。
- 草稿已删除、重建或 ID 返回 404 时，不能只重跑失败 job，否则会继续引用旧 ID。
  同版本标签和手动发布共用并发锁；构建期间不要删除、重建草稿或移动标签。
- 如果修改了工作流代码，需要按仓库正式发布重试规则从新 workflow 提交重新派发，
  `gh run rerun` 本身仍使用原工作流代码。
- GitHub 已正式发布时，跳过编译；Fusion 已 `ready` 的相同制品跳过上传。
- 上传过程中断时先尝试完成已有对象校验；对象缺失或长度错误后才重新上传。
- 任一签名、摘要、版本、发布策略或安装验证失败都会停止，不跳过验证强行发布。

发布资产上传每次最多等待五分钟，最多尝试三次；响应超时后先回读对象摘要和长度，
已经上传成功时直接复用，未完成才重试。Windows 正式签名和重签都直连
`api.github.com` 和 `uploads.github.com`，检出源码和下载资产仍使用签名机的代理。

Linux 与 Win7 某一架构失败时，可分别使用 `Repair Linux Release`、
`Repair Windows 7 Release`，传入原草稿的版本、源码提交、Release ID 与前端 run ID。
原生 Linux ARM64 链接使用 LLD，处理大体积程序中的 `R_AARCH64_CALL26` 跳转范围扩展。
原 run 保留失败记录，其它架构继续完成。全部补建成功后，`Verify Final Desktop Release`
的 `repair_run_ids` 接受逗号分隔的补建 run ID，并核对补建工作流、目标、签名结果和
日志中的相同源码/草稿身份。最终发布同时要求 Linux 双架构；开启 Win7 发布时还要求
Win7 双架构编译与签名通过，保留 Windows 实际安装和 macOS Intel 验证。
