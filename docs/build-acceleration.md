# 构建缓存与耗时

## 下一补丁版预热（2026-12-22）

成功发布 `v0.1.440` 的运行 `50271380251` 中，macOS Intel 与 ARM64 编译分别占 146.8 和 161.9 分钟，打包各约 3 分钟。之前的预热使用当前版本，而手动发布修改版本文件并生成新提交，成品键和前端构建标识都会变化。

预热与正式发布现按相同触发提交及版本化后的完整 Git 树匹配，提前准备五个平台的可执行文件。缓存命中时仍执行签名、组装和安装校验。命中率与实际耗时需在部署后的预热和发布中分别记录。使用方法见 [预热与提前检查](release-desktop.md#预热与提前检查)。

在 `0.1.443` 中，前端从 191 秒降至 14 秒，Linux ARM64 命中成品后从 4,736 秒降至 451 秒。Linux x64、Windows x64 和 macOS ARM64 的预热成品分别比查询晚了 71、1,610 和 4,385 秒。macOS Intel 预热被新推送取消。完整发布从 2 小时 3 分 36 秒变为 2 小时 55 分 54 秒。macOS 恢复为两个 Cargo job，Linux 双架构在内存达到 14 GiB、交换空间达到 20 GiB 时最多三个。

预热按提交隔离。正式发布匹配相同提交、源码树、目标和编译输入后等待对应任务产出，超时、取消、校验失败或输入变化时回到正常构建。下一版本可复用七天内的依赖归档，详见 [组件复用与排查](desktop-component-cache.md)。Fusion 制品最多同时上传两件。

## 桌面发布与重试（2026-12-01）

版本号和源码提交确定后，前端构建、内置运行时元数据校验与创建发布草稿并行启动。各平台打包仍使用同一个草稿和同一份前端产物。

Windows 签名机保留历史版本。验收上传按当前版本选择载荷、独立向导及各自的签名。独立补包流程校验标签对应的源码、向导身份和更新签名，再按 GitHub 上的 SHA-256 与大小续传。0.1.368 当时本机的 direct 目录含 27 个版本、5.86 GiB，当前版本四个文件合计 232.5 MiB。

macOS 预热和发布共享编译目标、工具链和本地依赖内容哈希。冷编译上限覆盖过往超过 170 分钟的构建，完整编译结果可供后续发布恢复。Windows x64 与 macOS 双架构在编译完成后保存可执行文件三天，下一次构建按源码提交、前端与原生资源、工具链、镜像版本及编译参数查找成品。摘要或架构校验失败时执行正常编译。此成品使用 Actions artifact 保存，避免数 GiB 的 Cargo 缓存竞争仓库缓存配额。

Next.js 使用 Git 提交号生成构建标识，使同一源码的前端重试保持一致。源码归档中没有 Git 信息时采用 Next.js 默认行为。签名、打包和安装验证在恢复成品后照常执行。


2026-09-23 起，星河通过源码链接进主程序。独立 worker 的成品缓存与 artifact
流程已停用；下面相关批次保留作历史记录。当前 prepare-worker action 只准备
版本元数据，星河编译使用应用的 Cargo/sccache 缓存。

## Linux 编译内存限制（2026-11-16）

Linux x64 补建 `43915796209` 已完成编译、AppImage 打包与上传。日志记录
总 swap 约 25 GiB，实际使用曾超过 6 GiB，最终桌面编译退出码为 0。
原先约 3 GiB 的 swap 无法覆盖这一阶段的实测需求；ARM64 结果单独核验。
ARM64 补建 `43925313129` 的应用编译已成功，之后打包 DEB/RPM 的合并步骤因
60 分钟时限退出，DEB 已完成而 RPM 未完成。补建任务再次确认 RPM 单独也需要超过
60 分钟。ARM64 将 DEB、RPM 与 AppImage 分开打包；RPM/AppImage 各使用 180 分钟时限，
ARM64 job 总时限为 360 分钟；重试复用已完成的应用编译产物，
慢速制品不再连带取消同一步骤中的其它制品。

`v0.1.349` 已使用限制后的并发，Linux x64 仍在单个 `rustc` 达到约 12 GiB、
内存等待增加后收到 runner shutdown 信号。并发限制不能约束单个编译单元的峰值。
托管 Linux job 现在由 `prepare-linux-memory.sh` 补充临时 swap，目标总量为 24 GiB；
先按可用磁盘预留 16 GiB 构建空间，预算不足时明确停止，不覆盖既有文件。
该步骤只作用于 GitHub hosted Linux，VM 结束后一起回收。`Repair Linux Release`
复用同源码、同草稿和原前端，单独补建失败架构；实际峰值与完成结果仍以重试记录为准。

`v0.1.347` 的 Linux x64 runner 失联；ARM64 在取消前已使用约 2.6 GiB swap，
内存等待明显增加。ARM64 的退出码 143 表示收到终止信号，日志没有证明发生 OOM kill。
桌面编译将 Linux x64 限制为两个 Cargo job、ARM64 为一个，并将依赖的
`codegen-units` 从 64 降到 16，以减少同时运行的 Rust/LLVM 编译任务。
优化级别、LTO、签名与发布门禁不变；新参数需要重建对应依赖缓存，实际耗时与
内存峰值仍须用后续 CI 记录确认。资源监控完整消费进程列表，避免 `head`
提前关闭管道造成 `sort: Broken pipe` 噪声。

## 当前桌面发布缓存（2026-10-16）

0.1.285 首轮 Windows 编译约 40 分钟、Intel Mac 约 57 分钟，三个平台的 Cargo
target 缓存均未命中。Rust 从上一版 1.99.0 随 stable 升到 1.99.1，补丁内容也变化了。
Intel 的 sccache Rust 命中率为 1.61%，缓存写入错误 584 次；错误统计没有给出具体
原因，不能据此认定为配额或限流。两台 Mac 只有 7 GiB 内存，swap 峰值约 3.9/4.6 GiB。

正常桌面发布和预热固定使用 Rust 1.99.1；Win7 继续使用原有 nightly。升级编译器时
同步更新 `release.yml`、`release-tauri.yml`、`release-windows-staged.yml` 和
`build-cache-probe.yml`，并重新预热。

缓存保留两层：Cargo target 仍使用补丁内容哈希形成精确恢复前缀，保护固定 mtime
的 path 依赖；sccache 使用按编译器、平台和目标隔离的本地磁盘缓存，按内容复用
普通依赖和补丁编译对象，每个目标最多 1 GiB。job 开始批量恢复，结束后只在有缓存
未命中且目录非空时保存一份增量更新后的完整对象缓存。后续源码修订可恢复同一
编译器/目标的对象集合，由 sccache 校验具体输入；不放宽 target 的恢复范围。
这会替代正常 hosted 桌面编译中的逐对象远端缓存读写，并增加每次 job 的批量传输。
安装、恢复和保存失败只影响缓存；真实编译及原有发布门禁仍须通过。
未指定 `cache-target` 的既有入口和 self-hosted 缓存行为保留。

`build-cache-probe.yml` 现在显示为 **Warm Desktop Build Cache**。main 上依赖、
补丁、原生 vendor、环境 helper 或缓存实现变化后，会提前构建 Windows x64 和两种
Mac 目标，也支持手动触发。它使用与发布相同的 Release 参数、features 和编译入口，
生成实际产物，不只运行 cargo check 或准备元数据；不执行签名和发布。同分支的新
预热会取消旧预热，主分支产生的缓存供后续发布读取。

日志和 step summary 会报告缓存命中、未命中、读写错误与是否请求保存；Windows
并行编译也归档 Cargo timings。比较前后时分别记录冷构建、相同输入热构建、补丁
变化后的构建。新缓存层首次需要建立，不能保证固定提速分钟数。
本次不更换 runner、不提高并发、不调整业务优化级别、不拆分主库；后续资源和架构
改动应以新的编译时长、换页与包体积数据决定。

## 引擎成品缓存

`prepare-xinghe-worker.mjs` 将编译和资源组装分开。各 CI 入口统一使用
`.github/actions/prepare-worker`，本地原有准备命令也支持复用成品。

- 成品按 target 保存在 `harness/xinghe-worker/target/bundle-cache/`，包含引擎、
  辅助程序和 SHA-256 清单。这个目录不会被签名步骤修改。
- 缓存键包含 worker、harness、patches、vendor 源码、Cargo 清单和锁文件、仓库
  Cargo 配置、编译入口脚本、Rust 版本和 host、target、编译环境参数。
- 应用版本、前端、打包脚本和 VC 运行库组装脚本不进入引擎编译缓存键。
- 命中后仍检查文件摘要、架构、上游身份和 ABI 导出，再复制到资源目录。
  缺少或损坏缓存文件会明确失败，不继续打包。
- 缓存核验成功后重建生成资源目录，避免签名机残留上一架构的 DLL。
- VC 运行库每次按当前编译机的正式 redist 目录补齐，最后执行原有完整资源验证。
  Windows 安装验证、代码签名和更新签名流程不因缓存跳过。

从旧资源缓存迁移时需一次重建。不同 target、工具链或编译参数不能共享二进制。
Windows 专用源码变化目前仍保守地影响所有 target，尚未对 Rust cfg 依赖做裁剪。
自定义系统 SDK、原生编译器或全局 Cargo 配置变化后，应清空对应本地成品缓存；
CI 镜像版本和显式编译参数已纳入缓存键。
不含 Git 元数据的源码归档继续使用正常 Cargo 构建，跳过成品缓存。
工作流选择旧版本源码且没有新 action 时，沿用旧准备命令，不要求修改已发布标签。

## 前端与下载

前端复用 `.next/cache` 编译缓存，每次仍从当前源码执行 `pnpm build`。
不把旧 `out/` 当成本次构建输出；同一源码的重试使用同一缓存键。

三个主要入口共用 `runtime-downloads` 缓存命名。下载配置更新时可以复用旧下载，
但所有实际组件仍按当前配置的校验和验证。已有压缩安装包上传不再二次压缩。

## 诊断

worker 编译和主要桌面 CI 构建都启用 Cargo `--timings`。CI 保留
`cargo-timings-<job>-<target>-<attempt>` artifact 七天；其中包含应用和 worker 的
HTML 报告。完整命中引擎缓存时，不会生成本次 worker 编译报告。
日志会显示 `compiler cache hit/miss` 和资源准备耗时。

这批改动不调整 LTO、优化等级、panic、库类型、系统权限或 runner 规格。
不保证全量冷构建十分钟完成；应分别比较首次构建、缓存命中、应用改动和引擎改动。

## 第二批：正常发布分阶段

正常 `Release` 工作流已接入 Windows 托管编译，x64/x86 并行，复用一次前端产物。
签名机只下载已校验输入、签名和封装，失败时可重试失败 job 而不重编成功部分。
签名输入通过 GitHub 草稿资产传输，使用实际验证过较快的 Release 下载通道；
签名成功后的资源才交给独立安装校验，临时草稿资产在正式发布前清理。

手动版本输入、自动上传 Fusion 和固定 1% 灰度的使用方法见 [自动发布](release-desktop.md)。

## 第三批：缓存瘦身与 worker 成品备份

正常 Release、GitHub 托管打包检查和 Windows 分阶段打包入口统一使用
`v1-desktop-app` 前缀。Rust 缓存只保存 `src-tauri` 的外部依赖编译结果及 Cargo
下载缓存，不再整包缓存 worker 的 `target`，也不保留应用自身的编译结果。
`sccache` 继续用于编译缓存。这样避免同时保存 worker 中间产物和独立成品，
减少多平台缓存互相挤占。切换后的应用依赖缓存需要首次重建；worker 原有
`xinghe-build-v2` 键保持不变，不因这次工作流调整强制重编。

worker 恢复顺序：

1. 按完整编译输入键恢复 Actions Cache。
2. 未命中时，查找同键、未过期的 worker artifact 并按 ID 下载。
3. 两处均不可用时，执行原有 Cargo 构建。
4. 复用或编译完成后，始终执行摘要、架构、上游身份、ABI 和资源组装验证。

artifact 只复用本仓库默认分支上 `push` / `workflow_dispatch` 运行产生的成品，
不接受 fork 或 PR 运行。默认分支的构建在 worker 校验完成后立即备份，后续应用
编译或签名失败不会使该成品失效。tag 触发的发布可读取默认分支的匹配备份，
但不会创建新的备份。调用工作流需要已有的 `actions: read` 权限。

备份包含 worker 动态库、helper 和 SHA-256 清单，先封装为 tar，保留 macOS/Linux
可执行权限。每个编译键只在没有可用备份时上传，保留 14 天，使用 artifact 存储，
不占 Actions Cache 容量；到期后可由仍有效的缓存或新构建重新生成。
查找、下载或上传服务失败会记录提示；下载失败回退缓存或编译。已下载但损坏的
归档、摘要或二进制校验失败仍会阻止发布。

第三批本身不删除远端旧缓存、不改变编译参数、签名机调度或发布顺序。旧缓存由 GitHub
自然淘汰；worker 源码、工具链或 runner 镜像变化仍会产生新键并重新编译。
macOS Intel 和 Apple Silicon 将星河代码直接链接到应用本体；发布校验检查
主程序中的锁定版本标记和 `runtime.json`，不再打包 worker 动态库或 helper。

验收时应分别记录首次构建、相同引擎输入的再次发布，以及 Actions Cache 未命中但
artifact 命中的构建耗时。2026-09-17 的 v0.1.211 中，macOS worker 准备约
34-36 分钟、Windows 约 50-52 分钟；这些是优化前的实测基线，不是提速后的保证。

## 第四批：编译速度优先与缩短发布等待

桌面应用库改为只生成 `rlib`，由桌面/服务器二进制链接，不再生成未分发的
`staticlib` 和 `cdylib`。星河代码直接链接进桌面程序，不分发 DLL、dylib 或 so。
当前项目发布桌面与服务器；将来若增加
Tauri Android/iOS，需要单独配置它们要求的库产物。

正常桌面发布、候选版、修复和托管/自托管打包检查统一使用
`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64`、`CARGO_PROFILE_RELEASE_LTO=off`。
这些参数同时用于应用和 worker。Cargo 的 `false` 仍启用 crate 内部 thin LTO，
`off` 才完全关闭；这次仍使用 Release profile，保留原有优化等级、strip 和
panic 恢复语义。Windows worker 仅构建实际分发的两个 sandbox helper，
不再顺带构建 `managed_deny_probe` 等未分发的诊断程序。

第四批改变了编译参数及 worker 构建脚本，因而覆盖第三批“无需强制重编”的前提：
第一次采用新参数时，worker 与 Rust 依赖缓存会重新建立，之后缓存及 artifact
备份均按新键复用。不同入口使用相同参数，避免同平台因 LTO 设置不同而反复构建。
本地普通构建和独立 server CI 的 profile 参数不随此次桌面 CI 优化调整。

正常 Release 的调度变化：

- Intel macOS 单独调用原有构建工作流，安装验证只等待自己的构建，不再等待
  Apple Silicon 或 Linux 重试。正式发布仍要求五个必选平台及全部原有验证成功。
- 可选 Linux ARM64 与其他平台同时开始，不再等待正式发布；改用原生
  `ubuntu-22.04-arm` 标准 runner，保留 Ubuntu 22.04 / glibc 兼容基线。
  原来的 x64 到 ARM64 交叉编译路径仍支持其他调用入口。
- ARM64 产物只上传到已创建的 release ID，不创建或提前发布 Release；该平台仍
  不阻断五平台正式发布。其完成时间不再固定叠加在正式发布时间之后。

2026-09-18 的 v0.1.213 Cargo 报告显示，macOS ARM64 应用库耗时 2661 秒，
最终 bin 仅 5.31 秒；Windows x64 worker 库耗时 1924.6 秒，应用库 1201 秒、
最终 bin 461.4 秒。本次优先处理这些编译/链接阶段，实际改善幅度须用新的报告确认。

速度优先会减少跨单元优化，可能增加包体积或影响运行时性能。安装包体积门禁、
签名及安装验证保持启用，不通过时停止发布。GitHub 仓库当前公开，标准 ARM
runner 不新增 runner 费用；硬件签名机仍只有一台，离线或排队仍会影响总耗时。

## 第五批：预构建引擎与并行编译

`Build Xinghe Workers` 在 main 的引擎源码、patches、Cargo 配置或相关准备脚本
变化时提前构建六个平台，也可手动运行。使用已有的精确编译键、成品缓存和
14 天 artifact 备份，不改变第四批编译参数或现有 worker 缓存键。

正常 Release 在创建草稿后同时启动 worker 与前端；应用在前端准备好后立即
编译，不等待 worker。worker 命中成品时只核验、重组资源和上传本次运行的
传输包。冷构建时两个 Rust 工程分属独立 runner，不争抢同机 CPU 和 Cargo 锁。

应用编译使用 `tauri.compile-only.conf.json`，仅暂时关闭打包资源复制，仍用
真实的当前前端生成 Tauri context，并保留原有平台配置和 features。
编译命令带 `--no-bundle --no-sign`。macOS/Linux 之后通过 tauri-action 的
`tauriScript` 扩展点调用官方 `tauri bundle`，恢复完整资源配置、签名和上传；
不会因恢复配置再次运行 Cargo。Windows 保持现有独立签名封装流程。

汇合时只读取当前 GitHub run 中名称包含目标架构和实际源码 SHA 的 worker
artifact。tar 保留可执行权限；恢复后要求原有完整编译键匹配，再验证文件摘要、
架构、上游身份、ABI 和 VC 运行库。消费者设置 `IYW_XINGHE_WORKER_REQUIRE_CACHE=1`，
身份不符会停止，不静默退回串行编译。生产者已结束而产物缺失时立即失败；
其他情况最多等待 90 分钟，且仍受 job 总超时约束。

worker 的独立依赖缓存只在成品缓存和备份都无法恢复时使用，前缀为
`v1-worker-dependencies`，不保留 worker 自身产物；Swatinem 在保存前清理
非依赖文件，成品先由自己的缓存和 artifact 保存。该缓存增加容量需求，
但不会让热发布每次下载完整 worker target；成品备份继续独立于 Cache 淘汰。

候选版和其他直接调用入口默认保留串行流程。只有正常 Release 显式开启
`parallel_worker` 并启动生产者。旧 tag 不含新配置/脚本时应使用新版本发布；
不能仅重跑旧 workflow 来启用新的任务图。

已对 GitHub 上现有 macOS ARM64 artifact 执行实际查询、下载和恢复验证，外层
SHA-256、清单、文件摘要、架构、版本、ABI、helper 与 tar 执行权限均通过检查。
完整并行发布与真实提速仍须在新工作流运行后比较 Cargo timings：
冷构建目标是使 worker 与应用耗时重叠，热构建目标是跳过 worker 编译。

## 缓存工具安装失败时降级

v0.1.216 的 Intel macOS worker 因下载 sccache 返回 HTTP 504，在恢复现成
worker 之前失败。独立 worker 流程现先恢复成品缓存和 artifact，仅在两者未
命中时安装可选 sccache；成品命中不需要下载编译缓存工具。

`.github/actions/setup-sccache` 固定使用当前已采用的 v0.18.0，安装失败或
可执行文件检查失败时清空 `RUSTC_WRAPPER`，后续使用普通 Cargo 编译。
正常桌面 macOS/Linux/Windows 构建也采用该可选安装入口。真实 Cargo 编译、
摘要和二进制校验失败仍然阻止发布，不因缓存工具降级而跳过。

关闭上游 action 的自动 post 统计，避免安装失败后再次调用未定义的路径；
显式统计只在 wrapper 可用时执行，统计失败不阻断发布。该调整不改变编译参数
或 worker 编译身份键，也不需要清空已有成品。独立 server 和其他旧检查入口
不在本次修复范围。已运行的 workflow 不会自动加载这次源码修改。

## macOS 长编译与 Linux ARM64 失联（2026-09-21）

实测基线：v0.1.226 macOS ARM64 应用编译 96.5 分钟，打包 2.6 分钟。
Cargo timings 中应用库耗时 5410.28 秒，其中代码生成 4532.04 秒；依赖准备
约 6 分钟。v0.1.227 macOS 两架构均在应用编译期间达到 120 分钟 job 上限。
两次发布的 Linux ARM64 均被 GitHub 标记为 runner 失联，尚无内核 OOM 证据。

两次 macOS 日志均出现 sccache 服务退出后回退本地编译。sccache v0.18.0
默认在 600 秒没有新请求后开始退出，最多只等活动请求 10 秒；大型 crate 可能
超过这个窗口。共享 setup 入口现在设置 `SCCACHE_IDLE_TIMEOUT=0` 和
`SCCACHE_CLIENT_SIDE=1`，使编译留在客户端，服务只负责缓存，避免空闲退出
中断长编译。服务重启后的统计会重置，不能据此认定应用库不可缓存。

正常发布的并行应用编译通过 `.github/scripts/release/compile-desktop.sh` 执行：

- macOS 两架构、Linux ARM64 使用 `CARGO_BUILD_JOBS=2`，仅应用 package 使用
  `opt-level=1`、`codegen-units=16`。这覆盖第四批对应用使用 64 单元的约定；
  依赖及 worker 保持原参数，包级参数只传给本次 Cargo，不进入 worker 身份键。
  Linux x64 继续使用主分支已有的应用 `opt-level=1`，不调整其并发或代码生成单元。
- 每 60 秒输出内存、swap、内存压力和占用最高的进程名，不记录命令参数。
  `/usr/bin/time` 输出编译峰值资源；非零退出时尽力收集 Linux OOM 记录，
  诊断失败不覆盖实际编译退出码。后台采样在编译退出时停止。
- 编译结束后立即归档 Cargo timings 和资源日志；后续 worker 等待或打包失败
  不影响已上传报告。runner 整机失联时无法保证 artifact 上传，但失联前已输出
  的采样可在 Actions 日志中排查。
- Rust 依赖缓存开启 `cache-on-failure`，runner 仍在线时尽力保留已编译依赖。
  不缓存应用成品，也不依赖缓存替代源码构建或签名校验。

这是针对已观察到的长编译和资源风险的缓解；OOM 尚未证实，实际提速和失联
是否消失需在新的 macOS/Linux ARM64 运行中比较。低优化级别也影响在应用内
实例化的泛型，可能影响运行性能和包体积，原有体积、签名及安装门禁继续生效。
本机 Windows 仅能完成 workflow、脚本语法和静态调用链验证，不代表目标平台
构建已通过。串行候选版入口暂不采用该应用 profile 覆盖。

依据：

- [v0.1.226 macOS ARM64](https://github.com/hwzlikewyh/iyw-claw/actions/runs/35550257838/job/106183903189)
- [v0.1.227 Linux ARM64](https://github.com/hwzlikewyh/iyw-claw/actions/runs/35567950494/job/106234067184)
- [sccache v0.18.0 配置](https://github.com/mozilla/sccache/blob/v0.18.0/docs/Configuration.md)
- [sccache 服务退出逻辑](https://github.com/mozilla/sccache/blob/v0.18.0/src/server.rs)
- [Cargo package profile 覆盖及泛型](https://doc.rust-lang.org/cargo/reference/profiles.html#overrides)
