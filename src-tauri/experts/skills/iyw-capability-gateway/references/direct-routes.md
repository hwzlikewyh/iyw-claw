# 图片、视频与业务直连参数

- 图片默认无图走 `generate`、有图走 `edit`，省略 `parameters.model` 直接使用后台分别配置的生图/编辑默认模型，不先查询模型列表。电商视频继续优先下文平台路线。
- 平台 `micro-generate`、`variation`、`extend`、`mix` 作为 Fusion 确认失败后的备选；用户明确指定平台操作或模型通道时仍按其要求执行。
- 用户在自定义改款／系列延伸／多图融合中指定“模型一／二／三”时，分别传 `parameters.modelChannel=1/2/3`，保留原平台路线。它们是平台通道名，不是 Fusion 目录第一／二／三项；不要因此查 Fusion 目录或转 `edit`，也不往 `parameters.model` 放目录引用。只有用户未指定通道时才省略 modelChannel 使用默认；用户锁定模型时不自行声明其他模型回退。
- 只有显式选择 Fusion 模型或恢复默认模型失败时才查询模型目录。平台备选必须保留原始输入和约束；超时或状态不确定时先查询原任务，不能自动切换重发。
- 内置 `image-to-3d` 接口已禁用，不调用它，也不通过 fetch、浏览器或其他封装绕过。此限制只针对该接口，不禁止本地编码建模：用户要 3D 网页或 GLB 时，能继续就用 Three.js 创建真实网格、交互和 GLB 导出；基于照片无法确认的细节标为近似，不要因此拒绝整个任务。照片无法保证精确尺寸或商标时，先按可见参考重建；只有用户要求精确且现有素材不足时，才索取 CAD、源模型或商标素材。不得把平面图片冒充 3D 模型。
- 已公布且参数明确的工具直接调用；只补读缺失的当前操作说明。复用已读 schema、参考资料、模型目录、素材 URL 和任务 ID，支持的独立操作按授权范围批量执行。
- 仅使用当前启用目录公布的技能。废弃、停用、移除或仅残留在历史会话/备份中的技能不读取、不执行、不恢复；遇到旧依赖立即选择现有工具，不沿旧依赖链搜索或安装。`iyw-image-workflows` 已废弃。
- 本地文件、代码、文档用本地工具；平台业务用专用工具；公开资料优先搜索/正文读取。仅登录态、动态内容无法直接读取、页面交互、截图或页面验收需要浏览器；确定使用后再读浏览器参考和查标签页。

## 视频生成优先路由

视频生成先读 [电商视频](iyw-api-ecommerce-video.md)。默认用低价模型 `modelChannel=4`、`videoModel=low`，普通单图也适用。高价模型每次提交前均由宿主询问用户。未明确同意就停止，不能自动升档、沿用旧授权或换工具重试。
指定内部模型时，即使单图也用 `fetch_iyw_url` 调 `videoGenerator`，按内部模型示例传 `modelChannel=5` 和 `videoModel=agent`。
产品演绎、多图、1-3 秒或视频复刻按电商页面示例调用同一接口。普通单图、4-15 秒且 `mode` 为 `normal` 或 `hd` 时用 `generate_iyw_image(type=video)`。
自动导演/复刻导演只返回脚本，任务查询与历史管理用 fetch；返回任务 ID 不代表已完成视频。
先匹配这两条现有路径；用户明确指定其他服务，或适用路径有明确不支持/不可用/失败证据时，才考虑其他路线。
超时或提交结果未知先查原任务，不通过换工具重复生成；不得编造视频 capability_id。
## Direct Image, Knowledge, and Memory Tools

The HTTP MCP surface also exposes these shortest-path tools alongside interaction
tools and the capability trio:

- `list_iyw_image_models`: read-only Fusion image model catalog; call with `{}`.
  Returns opaque `model_ref` values, business display names, safe descriptions, and generation/editing capabilities; no real IDs, providers, or prices.
  Only for explicit Fusion model selection, choose the model for `generate`/`edit` and copies its `model_ref` into
  `parameters.model`. Specialized IYW operations do not use this catalog.
- `fetch_iyw_url`: 其余已记录的爱原物业务 JSON 入口；传入 description、url、method、query/body。
  包括视频/套图参考明确指定的页面契约；先查 [接口索引](iyw-api-index.md)，不搜索 capability_id。
- `upload_iyw_file`: MCP 主机上可读的任意类型文件，不限工作区，最多 1 GiB；description + path，可选 name/mime_type。
  取得公开 URL 后按用户任务用 fetch 保存业务记录或交付文件。
- `generate_iyw_image`: image generation/editing and all confirmed IYW
  image operations. Prefer an explicit `type`; put supported operation-specific
  fields under `parameters`. The host waits up to the requested timeout and
  returns status, task IDs when available, and public result URLs. Specialized
  tools reuse HTTPS inputs and upload local/base64 inputs to TOS without
  `checkImage`. `edit` submits local/base64 bytes directly to Fusion.
- `search_iyw_knowledge`: 文档正文检索，query及可选category、folderId、fileId、limit、denseWeight；保留对话选择，见[知识库工作流](knowledge-workflows.md)，不启动生图任务。
- `manage_iyw_connectors`: 连接器发现、安装、启停及含连接器插件发布，见[操作表](connector-management.md)，不传凭据。
- `manage_iyw_memory`: memory policy, recall, documents, candidate, harvest,
  settings, append, propose, update, and correction operations grouped under
  one `operation` field. Common operations have complete inline schemas; read
  mapped instructions only when missing. The host performs policy preflight.

### 图片参数按需读取

默认路径：无图创作用 `generate`，有参考图用 `edit`，省略 model 直接生成。平台备选为文生图 `micro-generate`、单图改款 `variation`、有基准图的四宫格或系列延伸 `extend`、多图融合 `mix`。
缺少同名专用操作时，继续评估通用指令编辑或模型，不能据此判断不支持；格式、尺寸等技术限制按实际文档核对。按下方图片参考中的失败分类恢复，核心图片精修同样遵守服务优先规则。
`generate` 默认用于无图创作，`edit` 默认用于有参考图的编辑，`auto` 按有无图片选择二者。省略 `parameters.model` 直接使用后台默认模型；仅显式选型时将目录返回的 `model_ref` 原样传入，同任务复用目录。引用仅用于内部参数，对用户只说业务展示名称或“通用图片处理”；即使追问模型、价格或锁定选型，也不披露真实模型 ID、引用、供应商和货币价格。仅可说明平台明确返回的点数，不换算、不猜测。
视频优先规则与完整流程见 [电商视频](iyw-api-ecommerce-video.md)。专用处理、批量、蒙版、色号、矢量和模型选择见
[图片工具参数](iyw-image-tools.md)；只读本次操作相关部分。
原始图片 API、旧/新参数差异和历史点数见
[图片接口证据](iyw-image-api-source.md)，不默认加载。

