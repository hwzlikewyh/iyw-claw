# 电商视频：生成、导演与任务管理

视频生成优先走本 Skill 的 `generate_iyw_image` / `fetch_iyw_url`。本篇覆盖内部模型图转视频、产品演绎、参考视频复刻、自动导演、生成进度和历史管理。无需搜索或注册视频 capability_id。商品图片系列见 [商品套图](iyw-api-product-kits.md)。

## 模型选择与确认

- 默认使用低价模型，显式传 `modelChannel=4`、`videoModel=low`。普通单图、文生视频、产品演绎、复刻和重新生成都遵守此规则。未指定模型时直接走低价，不额外询问。不要因提示词含“高清”“效果最好”、画面文字多、低价任务失败或历史记录用过高价而自动升级。
- 仅用户指定中价时用 `modelChannel=4`、`videoModel=wan`。内部模型只在用户指定时使用。低价无法满足要求时，说明限制和可选方案，保留原素材和需求，不擅自改模型或规格。
- 高价模型（`modelChannel=3` 或 `videoModel=seedance`）每次生成前必须询问用户。宿主会在发送请求前提供本次费用确认，无需重复提问。取消、跳过、超时、无法提问或未明确同意，均停止提交，不能换入口继续。一次确认只适用于当前任务，重新生成和追加任务需再次确认。只查询已有任务不需要确认。
- 如用户明确选择独立视频工具 `generate_iyw_video`，省略 `parameters.model` 可按可比单价优先低价。仅显式选型时使用 `list_iyw_video_models` 的引用。较高或无法核实的费用需确认。已有任务只传 `parameters.task_id` 续查。

模型档位及提交字段按 AI 工作台 `ecommerceVideo.vue` 的 `submit`、`seedancePayload` 和 `runVideoGenerate` 核对。内部模型另有 2026-12-28 创建成功回包，仅确认任务受理。历史查询依据 `getCommerceTasks` 抓包。

## 先选调用路径

| 任务 | 现有入口 | 选择依据 |
| --- | --- | --- |
| 指定“爱原物内部视频通道”或“内部模型” | `fetch_iyw_url` -> `videoGenerator` | 优先匹配内部模型示例。单图、15 秒也走此路径，使用 `modelChannel=5` 和 `videoModel=agent` |
| 文生视频、自由创作、产品演绎、视频复刻、多图或 1-3 秒视频 | `fetch_iyw_url` -> `videoGenerator` | 默认 `modelChannel=4`、`videoModel=low`，按场景传 `scene`，保留全部参考素材 |
| 符合旧工具契约的普通单图视频 | `generate_iyw_image`，`type:video` | 单图 + prompt，ratio、4-15 秒整数 duration，低价用 `mode=normal`。`mode=hd` 不能授权升档。若要求高清，先说明低价只支持 720p，不擅自降低画质。主机上传图片并等待任务 |
| 指定高价的产品演绎或自由创作 | `fetch_iyw_url` -> `videoGenerator` | 高价请求传 `modelChannel=3`、`mode=normal` 或 `hd`、4-15 秒、画幅、提示词和参考素材，页面省略 `videoModel`、`scene` 和 `productStyle`。先等宿主确认，不能用于复刻 |
| 自动导演、智能复刻提示词 | `fetch_iyw_url` -> `videoAutoDirector` / `videoRemakeDirector` | 返回脚本；页面用 userHint，现有同名图片工具类型仍强制 prompt，未做 prompt -> userHint 映射 |
| 查询进度、视频历史、删除任务 | `fetch_iyw_url` | 保留真实 taskId；删除需属于用户当前授权 |

上述 fetch 路径是已知页面契约的现有网关入口，参数不匹配可在提交前判断，无需先制造工具失败。不要为通过旧校验补虚构 mode、丢参考图或改变时长。仅在用户指定其他服务，或适用的爱原物路径有明确不支持、不可用或失败证据时考虑其他路线；超时/未知结果不构成重新生成的依据。

不先查 `list_iyw_image_models`，它只提供图片模型。不要将视频页内部通道编号说成模型名称，也不要将“返回脚本”或“任务创建成功”描述为“视频已生成”。

用户要求按其偏好定风格时，先使用当前对话中已明确的偏好。需要补充历史偏好时，按记忆工作流读取可用记录，将偏好写入最终提示词。仅产品演绎另设 `productStyle`。没有可用偏好且风格会影响成片时，提交生成前询问一次。

## 请求约定与输入

本篇所有业务接口均为 `POST https://gateway.iyw.cn/ai-application/api/commerce/` + 下表操作名，JSON 请求体。fetch 传完整 URL、`method:POST`、具体动作 `description` 和 `body`；先读 [HTTP 约定](iyw-http.md)。

- 登录由主机处理；不读取 Cookie，不提供 token/tokenInfo。HTTP 成功后仍检查 `body.code === 1`。
- 图片/参考视频先复用可访问 URL。fetch 不上传文件，本地素材使用 [upload_iyw_file](iyw-upload.md)，上限 1 GiB；符合图片工具契约时由图片工具自行处理输入。
- 页面产品图最多 9 张，允许 webp/jpg/jpeg/png/gif/bmp；参考视频允许 mp4/mov/avi/mkv/webm，建议不超过 30 秒。页面的图片压缩（最长边 2048px、质量 0.9）属于前端行为，不代表工具会自动完成。
- 缺少所需商品图或复刻视频时取得实际素材，不编造 URL，也不自动改为无图生成。

## 视频生成

`videoGenerator` 只创建任务。`fetch_iyw_url` 返回 `ok=true`、`body.code=1` 且 `body.data.taskId` 为非空字符串时，原样保留 ID 并用 `getCommerceTaskDetail` 查询，不转成数字。业务失败时保留 `body.message`，结果不明时按下文核对历史，避免重复提交。

### 内部模型图转视频

用 `fetch_iyw_url` 提交，将 `reference` 换成实际单图 URL，`prompt` 填入本次提示词。按用户要求填写秒数 `duration` 和画幅 `ratio`，示例中的 15 秒和 `9:16` 来自抓包。用 `headers` 覆盖工具默认的来源页，登录凭证由主机注入。

```json
{
  "description": "使用内部模型生成视频",
  "url": "https://gateway.iyw.cn/ai-application/api/commerce/videoGenerator",
  "method": "POST",
  "headers": {
    "origin": "https://ai.iyw.cn",
    "referer": "https://ai.iyw.cn/"
  },
  "body": {
    "duration": 15,
    "ratio": "9:16",
    "reference": "https://example.com/reference.png",
    "prompt": "小狗吃饭",
    "channelName": "视频生成",
    "toolName": "video",
    "modelChannel": 5,
    "videoModel": "agent"
  }
}
```

请求体只传上述八个字段。省略 `mode`、`scene`、`productStyle` 和复刻视频字段。若用户同时指定内部模型和多图或复刻，先核对该组合的支持情况，不截取首图或自行切换通道。

创建回包中 `data.prompt` 可能为空字符串，保留提交时的提示词，不因此重发。`data.referenceImage` 是输入图，`data.commerceType="video"` 和 `data.createTime` 可用于核对任务。成片地址从详情中获取。

### 电商页面的低价生成、产品演绎与视频复刻

默认使用以下低价请求体。文生视频和普通自由创作用 `scene=free`，无参考图时传空字符串。产品演绎与复刻按实际任务提供素材。通道 4 省略 `mode`。

| body 字段 | 页面类型与约束 |
| --- | --- |
| `duration` | number，低价自由创作、产品演绎和复刻 1-45 秒，默认 15；旧工具只接受 4-15 的整数 |
| `ratio` | string，默认 `9:16`；低价支持 `16:9/9:16/4:3/1:1/3:4`，不自动把 `21:9` 换成其他比例 |
| `reference` | string，产品图 URL；多张用英文逗号连接，最多 9 张，不是 imageUrls 数组 |
| `prompt` | string，最终提示词最多 4000 字；product 场景包含成片风格说明 |
| `channelName` | `视频生成` |
| `toolName` | 固定 `video` |
| `modelChannel` | number，低价与中价均为 `4` |
| `videoModel` | string，默认 `low`，仅指定中价时用 `wan` |
| `resolution` | `720p` |
| `scene` | `product`（产品演绎）、`free`（自由创作）或 `remake`（复刻视频） |
| `productStyle` | 仅 product：`talk` 口播带货 / `showcase` 展示型 / `dance` 跳舞种草 / `interact` 互动使用 |
| `reference_videos` | 仅 remake：参考视频 URL 字符串 |
| `reference_video_durations` | 仅 remake：实际参考视频时长，秒数字符串；与目标 duration 区分 |

产品演绎示例（使用 fetch；替换示例地址和提示词再调用）：

```json
{
  "description": "使用低价模型生成商品口播视频",
  "url": "https://gateway.iyw.cn/ai-application/api/commerce/videoGenerator",
  "method": "POST",
  "body": {
    "duration": 15,
    "ratio": "9:16",
    "reference": "https://example.com/product-a.jpg,https://example.com/product-b.jpg",
    "prompt": "【成片风格：口播带货】成片类型：口播带货。人物面向镜头多段口播卖点，边讲边展示产品；无人物则产品特写+旁白。\n\n替换为用户要求及已确认的商品卖点",
    "channelName": "视频生成",
    "toolName": "video",
    "modelChannel": 4,
    "videoModel": "low",
    "resolution": "720p",
    "scene": "product",
    "productStyle": "talk"
  }
}
```

复刻时设置 `scene:remake`，省略 productStyle，传真实 `reference_videos` 与 `reference_video_durations`；保持这两个字段的下划线命名。参考视频时长不能用目标 duration 猜填。

## 导演与脚本

| 操作 | body | 返回 |
| --- | --- | --- |
| `videoAutoDirector` | `imageUrls:string[]`、`duration:number`（默认 15）、`ratio:string`（默认 9:16）、`userHint:string`、`style:string`（productStyle 值）、`platform:string`、`language:string` | `data.script` |
| `videoRemakeDirector` | `videoUrl:string`（http/https）、`imageUrls:string[]`、`duration:number`、`ratio:string`、可选 `userHint:string`（最多 500 字） | `data.script` |

自动导演的 platform 示例为 `tiktok/taobao/xiaohongshu/amazon/1688/temu`；language 按页面传中文名称：`中文/英文/日语/韩语/西班牙语/俄语`，不能混用套图的 en/zh 等编码。自动导演 userHint 的长度上限未在来源单独确认，不借用其他操作的限制。

只需脚本时交付 script。用户要求成片时，将脚本与用户要求整理为最终 prompt，按所选生成路径提交一次 videoGenerator。电商页面的 prompt 最多 4000 字。导演调用本身不会完成视频生成，也不为已有完整提示词自动增加一轮导演调用。

## 进度、历史与删除

| 操作 | body | 结果与用途 |
| --- | --- | --- |
| `getCommerceTaskDetail` | `taskId:string` | `data.images[0].image` 是成品视频地址；结合 process 判断状态 |
| `getCommerceTasks` | `page:number`（从 1 开始）、`pageSize:number`（页面 10）、`commerceType:"video"`、`word/startDate/endDate:string`（无筛选为空串）、`processes:number[]`（页面 `[2,10,20]`） | `data.list` + `data.totalCount`；每条含 taskId/process/prompt/referenceImage/images/reason/createTime/finishTime/jsonData/stats |
| `removeTaskOrImage` | `taskId:string` | 检查 code/message；仅删除用户指定的任务，不为处理失败自动删除 |

查询示例（替换为生成结果中的 taskId）：

```json
{
  "description": "查询视频生成进度",
  "url": "https://gateway.iyw.cn/ai-application/api/commerce/getCommerceTaskDetail",
  "method": "POST",
  "body": { "taskId": "TASK_ID_FROM_RESPONSE" }
}
```

| process | 含义与下一步 |
| --- | --- |
| `1` / `2` | 排队 / 处理中；保留 taskId，继续查询 |
| `10` | 成功；取得非空视频 URL 后交付，cover 只作封面 |
| `20` / `30` | 失败；保留 taskId 和 reason/message，停止轮询 |
| 缺失或未知 | 不猜完成状态；查询详情或明确报告未知 |

手动查询可间隔约 5 秒，等待窗口参考页面 600 秒倒计时；这是本工作流的轮询建议，来源未确认视频页的精确轮询间隔。窗口结束仍处理中时交付任务状态与 ID，可通过历史继续查询，不自动再提交。

HTTP timeout_seconds（默认 60 秒）是单次请求上限，页面 600 秒倒计时是异步等待窗口。网络异常、取消或响应不完整可能发生在提交之后。先查已有 taskId，缺失 ID 时按时间筛选历史并核对参考图。内部模型可能返回空 prompt，避免仅按关键词查找。无法唯一确认就保留未知，不能换工具或服务重复生成。页面历史默认过滤不包含排队 1 和失败 30，列表缺失不证明任务不存在。

成功后用 `present_task_files` 交付已确认的视频 URL；保留原地址及所需查询参数。旧 video 工具没有完整 metadata.result，必要时用 fetch 重查详情获取原始视频 URL；不把非图片媒体声明为图片预览成功，也不通过 fetch 下载大视频（响应上限 2 MiB）。
