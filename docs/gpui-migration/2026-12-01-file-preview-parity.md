# 文件预览对照（2026-12-01）

## 原前端依据

- 成果入口：`task-artifact-dialog.tsx`、`task-artifact-preview.tsx`、`task-artifact-preview-loader.ts`。
- 类型分派：`workspace-file-preview-loader.ts`、`workspace-file-preview.tsx`、`binary-preview.ts`、`language-detect.ts`。
- 成果弹窗：1024×min(672, viewport−32)，26 px 圆角，48 px 标题栏，全文内容裁剪；全屏无圆角。
- PDF：`pdf-preview.tsx`、`pdf-page.tsx`、`use-pdf-viewer.ts`、`pdf-controls.tsx`，连续 PDFViewer，pagechanging 回写页码，scrollPageIntoView 定位，按首张页面宽度和容器宽度减 40 px 缩放，页面像素上限 8,000,000。
- HTML：`html-preview.tsx`、`html-preview-inline.ts`，在所属项目内解析资源，默认允许脚本，隔离同源身份和宿主权限，源码读取上限 100 MiB。

## 实现状态

| 类型 | 原版行为 | 当前原生迁移状态 |
| --- | --- | --- |
| PDF | 连续滚动、跳页、缩放、全屏、文本层 | 连续滚动等主要导航已实窗；文本层/链接/搜索缺失 |
| HTML/HTM | 页面布局、脚本、项目内图片/CSS/字体资源 | 浏览器仅绘制文档，外框原生；HTML 压缩包实际报告已显示图片 |
| HTML ZIP | 原源码无 ZIP 自动 HTML 分派 | 本轮针对真实成果补充，唯一 HTML 自动打开，多入口选择，不落盘解压 |
| Markdown | 正文、相对资源、复制/选择 | 工作区及成果入口共用原生 Markdown 正文，已实窗检查标题和列表。文件大纲、缩放和相对资源仍待对齐 |
| 文本/代码 | 最多 2 MiB、截断提示、选择复制 | 成果与工作区共用原生只读控件和 2 MiB 的后端读取限制。工作区 JSON 全文与磁盘文件核对一致 |
| CSV/TSV | 引号/多行解析、虚拟行、固定表头，最多 5000 行/100 列 | 两处均接入原生表格，固定表头并虚拟化正文。使用已有 CSV 文件确认四列及多行渲染，TSV 的独立实窗和跨行复制仍待验证 |
| 图片 | 原图、缩放/旋转、编辑、画廊导航 | 成果仅基础图像显示，未复原全部工具；聊天图片另有原生查看器 |
| DOCX/XLSX/PPTX | OfficeCLI 会话、租约续期、失败恢复、关闭释放 | 尚待原生宿主接通，不能只调用 open 接口而遗漏生命周期 |
| 音频/视频 | 播放、拖动、音量、全屏 | 尚待原生预览接通 |
| GLB/GLTF | 3D 模型、旋转/缩放、资源读取与释放 | 尚待原生预览接通 |
| 目录/远程 URL | 文件列表、远程预览类型、失败提示 | 尚待逐项对齐 |

## 本轮验证与边界

- 真实 16 页 PDF 跨页连续滚动时可同时看到第 1 页尾部和第 2 页头部，页码为 2；输入 5 定位第 5 页，下一页到 6，全屏保留当前页。
- 真实 HTML 成果为包含一个 HTML、charts/*.svg 和 img/* 的 ZIP；原生外框中浏览器内容显示报告封面与图片。
- Windows 隐藏 helper 的输入来自 stdin，代码嵌入程序，文件路径不插入 shell。预览关闭取消自身 worker；无新增依赖、临时解压目录或持久测试夹具。
- 0.1.416 合并后的原生构建、前端类型检查和静态导出均通过。PDF 放大与 HTML 预览实窗核对了四角，HTML 菜单的“复制路径”可点击并返回 ZIP 路径，页面在菜单关闭后继续显示。
- 对同一份 16 页报告的实窗抽查中，PDF 首页首次打开约 1.4–1.8 秒，预取到的下一页和同文件再次打开约 0.1 秒。关闭后验证进程数从 1 降为 0。HTML 保留最近一份小型压缩包的资源，并短时复用浏览器环境。按文档加载完成计时，观察到首次约 3 秒，再次打开约 1.2–2.7 秒。样本限于本机和这份报告。

- 新的文件入口构建已通过，快捷方式已指向 `gpui-file-parity-20261202`。实窗截图位于 `artifacts/gpui-native-csv-20261202.png` 和 `artifacts/gpui-workspace-markdown-20261202.png`。
