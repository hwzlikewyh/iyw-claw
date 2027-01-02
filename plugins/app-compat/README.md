# 原助理工作台插件制包

从 iyw-claw 根目录执行。脚本只生成作者包。安装、授权、市场上传和发布各自独立。
市场输入取自同一条目旧版的下载包，先核对 ZIP、全文件摘要与原受众。保留隐藏的
`.iyw-plugin.json`。上游目录保留原始版本与许可，输出使用独立空目录。
工作台入口、项目、权限与关闭要求见[工作台规范](../../docs/workbench-capabilities.md)。

## 工作台兼容修订候选

以 0.1.461 同期市场归档为输入。每次选择一个已核实的插件根目录，输出目录必须不存在。脚本按名称、版本和源码片段核对，匹配失败需复核上游差异。不要在用户安装目录原地修改。

```powershell
node plugins/app-compat/repair.mjs "$packages/cowart" "$out/cowart"
node src-tauri/experts/skills/plugin-creator/scripts/validate_plugin_preparation.mjs "$out/cowart"
```

| 插件 | 输入 → 候选 | 需要在宿主中复核 |
| --- | --- | --- |
| Cowart | 0.1.32 → 0.1.33 | 受管 Node 下中文、空格和 Windows 扩展路径，读取失败重试，后台保存和拒写保留页面 |
| Excalidraw | 0.3.10 → 0.3.11 | 空项目新建，重命名、导出，选择图形和整图提问，保存失败时另存副本 |
| Word、表格、演示预览 | 0.2.11 → 0.2.12 | 空页选文件，引用确认和取消，关闭后当前视图保持为空 |
| PDF 预览 | 0.2.12 → 0.2.13 | 同上，核对引用的实际页码 |
| 无限画布 | 0.1.25 → 0.1.26 | 页面、客户端与服务版本对应，重开能恢复对象，第二个项目保持独立 |
| 七个 Craft | 0.2.8 → 0.2.9 | 后台命令和保存，草稿转正，连接中关闭，重启后读取真实输出。音频工程核对实际后缀与同名保护 |
| 图像编辑、PDFCraft | 0.1.2 → 0.1.3 | 另查偏好落盘、等待其他窗口时取消、解绑失败后能继续编辑 |

候选目录保留原历史、市场身份、上游许可和最低客户端声明。Office 也可用[对应上游快照](../office-ports/README.md)重制，除历史说明外逐文件比对。校验清单和资源摘要后再走宿主授权、打开、操作、关闭、重开，用实际文件内容判断成功。服务启动或页面握手只能确认对应阶段。

白板 0.3.11 与七个 Craft 0.2.9 补齐旧包为空的 `permissions.workspace`。白板按项目内相对路径读取画板数据，只写入 .excalidraw、PNG 和 SVG。七个编辑器与图像及 PDF 编辑器一致，在当前项目内按用户选择的路径打开、导入、保存和导出。运行时仍需校验目标属于当前项目。制包时若旧声明已变则停止核对。权限摘要变化后由用户在能力市场核对并确认更新，不能沿用固定项或项目绑定代为授权。

Cowart 正式发行前按 Fusion 的 `docs/cowart-plugin-import.md` 确认 tldraw 生产许可、域名和密钥配置。保留界面中的许可提示。

## 0.1.461 同期市场版本

本轮公开发行 14 个项目插件、4 个独立页面和 18 个技能与工具插件。剪辑台从 0.6.3
同步至 OpenFilm 0.6.4，使用下方的剪辑台制包流程。社媒线索沿用独立的组织发行流程。

其余 35 个插件基于各自上一市场版补充使用说明，修订号加一。项目和页面最低宿主仍为
0.1.460，技能和工具仍为 0.1.363。复核时按市场条目标识匹配，只允许以下两处文件变动。

1. `.iyw-plugin.json` 只改 `version`，沿用绑定、权限、组件和最低宿主版本。
2. 13 个项目和 4 个页面在 `IYW_COMPAT_CHANGES.md` 开头补充保存、重开与版本说明。
   18 个技能和工具在 `PROVENANCE.json` 同步发行版本，用 `distributionUpdate`
   记录上一版、上一版 ZIP 的 SHA-256、最低宿主和使用提示，保持上游版本不变。

| 入口 | 已发布的市场版本 |
| --- | --- |
| 项目 | 剪辑台 0.6.4、无限画布 0.1.25、Cowart 0.1.32、Blender 0.5.3、Excalidraw 0.3.10、图像编辑与 PDF 编辑 0.1.2、七个 Craft 0.2.8 |
| 独立页面 | Word、演示文稿、电子表格 0.2.11，PDF 0.2.12 |
| 会话技能 | Word、Excel、PowerPoint 制作 0.2.11，PDF 工具 0.2.12，Unity 0.1.11，可视化和技能制作 0.1.6，插件制作 0.1.9 |
| 其他技能与工具 | 配置指南 0.3.5，Godot 0.4.7，Rodin 与 Unreal 0.1.8，配图检索 0.1.6，KiCad 0.6.7，飞书与 Tripo 0.1.9，LibTV 0.2.6，旧会话恢复 0.1.7 |

发布后重新下载 ZIP，比对摘要、文件清单和逐文件摘要。检查更新时上一版应返回
`update_available`，新版应返回 `up_to_date`。核对本机安装版本时另查安装记录，
下载到缓存后还需完成安装和必要的授权。

## 工作台适配基线与剪辑台

| 制包入口 | 输入 | 产物 |
| --- | --- | --- |
| `projects.mjs` | 11 个已核对的旧市场包，共用一个父目录，每包按市场名分目录 | 七个 Craft 0.2.6 → 0.2.7，图像编辑、PDFCraft 0.1.0 → 0.1.1，Excalidraw 0.3.7 → 0.3.9，Cowart 0.1.29 → 0.1.31 |
| `blender.mjs` | Blender 插件 0.5.2 解压后的插件根目录 | iyw-blender 0.5.2，新增工作区只读权限，需按宿主提示授权 |
| `skills.mjs` | 八个市场技能包、同源上游快照 | Word、Excel、PowerPoint 0.2.10，PDF 工具 0.2.11，Unity 0.1.10，Visualize 0.1.5，插件制作 0.1.8，技能制作 0.1.5 |
| `skills.mjs` 的 `--guides` 模式 | 配置指南、Godot、Hyper3D Rodin、配图检索、KiCad、飞书、LibTV、旧会话、Tripo、Unreal 的十个旧市场包 | 校对 21 份技能说明与触发描述，沿用原上游、许可与工具契约 |
| [Office](../office-ports/README.md) | 四种文档上游快照 | 三个文档页面 0.2.10，PDF 页面 0.2.11 |
| [无限画布](../infinite-canvas/CHANGELOG.md) | 仓库中保留的兼容源码 | 0.1.24，沿用 v0.20.0 存储，移植 v1.1.0 对齐与图标 |
| `studio/build.mjs` | OpenFilm v0.6.4 与 iyw-openfilm 0.3.12 | 原助理剪辑台 0.6.4，沿用宿主 Studio 启动通道 |

`$packages` 指向旧包父目录，`$snapshots` 包含 `blender/`、`unity/`、`visualize/0.1.2/`
和 Office 的四个版本目录。Unity 使用上游 0.1.6。页面包最低宿主为已发布的 0.1.460，
技能包沿用 0.1.363。未来升级时按实测结果选取最低宿主版本。

```powershell
node plugins/app-compat/projects.mjs "$packages" "$out/projects" 0.1.460
node plugins/app-compat/blender.mjs "$snapshots/blender" "$out/blender" 0.1.460
node plugins/app-compat/skills.mjs "$packages" "$snapshots" "$out/skills"
node plugins/app-compat/skills.mjs "$packages" --guides "$out/skills"
node plugins/office-ports/build.mjs --cache "$snapshots" --output "$out/office" --min-client-version 0.1.460
```

七个 Craft 为 CADCraft、DeckCraft、DesignCraft、GridCraft、SoundCraft、VectorCraft 和
WordCraft。保留原应用键和会话入口。空项目可以打开编辑器，白板可新建、导入或重新打开。
按项目切换两次并重开，核对已保存内容、草稿接续和后台结果的归属。关闭保存失败时保留页面。
白板 0.3.9 仅在宿主声明支持会话状态时同步最近标签。新建、打开、切换或关闭画板后检查页面提示区，
确认未支持该能力时不报错。拒绝实际文件写入时仍须提示、阻止关闭并允许保存副本。
技能与工具保留原有调用方式。`--guides` 的十包仅允许更新 SKILL.md、来源记录和版本，
须比对原包全文件清单与摘要，尤其检查 Tripo 连接器、CLI 安装脚本与旧会话脚本。
旧会话查找使用隔离样本预演，不得向当前原助理数据库写入。社媒线索请按[独立的定向发行流程](../social-leads/README.md)验收。

## 剪辑台

`$original` 使用 [OpenFilm v0.6.4](https://github.com/openfilm/openfilm/tree/ac2db1e1910bd7066c45641f7ca7911e53d52171)
的干净 Git 检出目录。`$copy` 是同一提交的独立源码副本，不能与原目录共用文件或链接。
在副本里用上游指定的 pnpm 9.15.9 和锁文件安装依赖，构建网页。原始目录始终只读。

```powershell
node plugins/app-compat/studio/ui.mjs "$original" "$copy"
pnpm --dir "$copy" --filter 'openfilm...' --filter './plugins/*' install --frozen-lockfile --ignore-scripts
pnpm --dir "$copy" --filter openfilm build:ui
node plugins/app-compat/studio/build.mjs "$original" "$copy" "$packages/iyw-openfilm" "$out/openfilm" 0.1.460
```

保留许可、商标说明和会话绑定。运行依赖按文件及 Brotli 块校验后在当前账号的插件数据目录展开。
正式验收应覆盖旧进程接续、两个项目并行、双目录冲突、跨账号拒绝、缓存损坏拒绝以及影片检查与导出。
导出需要本机提供浏览器和 ffmpeg。项目历史依赖 Git。详见[使用指南](studio/guide.md)。

## 早期资源与关闭修复

对已按市场文件摘要校验的发布包执行：

```powershell
node plugins/app-compat/repair.mjs <原发布包目录> <全新的输出目录>
```

支持 Cowart 0.1.28 → 0.1.29、Infinite Canvas 0.1.22 → 0.1.23、
Excalidraw 0.3.6 → 0.3.7，以及 Documents / PDF / Presentations /
Spreadsheets 0.1.0 → 0.1.1。脚本精确校验修补锚点，源版本或源码不匹配时失败；
原包保持只读，不自动上传或安装。

Excalidraw 将完整文档资源迁移为 ui://excalidraw/document/{id}，同步服务端、
UI 和声明；关闭等待已有 flush。Cowart 关闭前等待最后一帧变更进入保存队列及
画布保存，失败继续交给宿主处理。四个 Office 预览释放当前 view。Infinite Canvas
在连接前注册关闭回调，初始化失败也能释放已创建的资源。

复用原权限、依赖、许可证和最低客户端版本；缺少最低版本的 Cowart 使用已验证
发行版 0.1.363。新包保留原市场 ID，通过既有逐文件上传接口发布不可变新版本。
发布前须验证 MCP 资源、浏览器保存/失败行为与文件摘要；发布后下载 ZIP 逐文件复核。

源码入口同时修改 Office adaptPanel 和 Infinite Canvas boot。外部预构建插件采用
受版本约束的作者补丁，后续升级上游版本需重新核验锚点与保存语义。
