# 社媒线索

原助理 Plugin v2 固定会话插件。像 OpenFilm 一样在主窗口整页呈现自己的业务界面，桌面端可从「更多」主动移窗。保留历史入口 `workbench-single-window-inbox`，兼容已有固定项、会话、定时任务和宿主校验。旧版宿主仍可能自动开窗。页面、交互、解析和保存逻辑随插件包交付。组织分发与宿主适配见[工作台规范](../../docs/workbench-capabilities.md)。

## 在原助理中使用

1. 在已授权的组织里安装并确认权限。通过「固定」或「设置」选择左侧入口或设为启动首页。再次打开会复用对应会话。仅打开页面不会发起平台查询。
2. 在「采集任务」选择平台并填写采集对象。中文选词后可直接点保存，无需先点加号。回车、加号和逗号都能添加词条。关键词和排除词各最多 10 条，超限时可原地修正。再设置筛选、评论范围、时间和采集后的操作。编辑时自动保存草稿，保存任务不会启用采集。复制仅复制设置。
3. 在「线索」切换列表、封面和专注视图。按任务、匹配度、意向或正文搜索。展开原帖、主评论和楼中楼，选择评论或作者。键盘快捷键见下文。
4. 在「复盘」查看回复、采用情况和整帖状态。撤销发送标记会保留已发文字作为草稿。需要重新处理整帖时，单独放回待处理队列。复制、标记已发、完成帖子均不调用发布接口。

## 默认模型与路由组

- 右上角「模型设置」按当前账号保存选择。可跟随绑定的原会话，也可搜索并指定模型或路由组。设置不改原会话、其他账号或全局模型偏好。未连接宿主时不展示虚构模型。
- 单次拟回复和采集任务可分别选择模型或组。留空时使用插件默认值。启用自动采集时，宿主将实际选中的模型 ID 或 `route-group:<id>` 绑定到计划。切换默认值不改变已启用计划。要换模型，先暂停，修改后重新确认。
- 模型目录来自当前账号和 Agent。普通模型需已启用并支持结构化输出。组由 Fusion 按当时组内策略选择实际模型和渠道。选择器与运行确认仅显示模型名称或路由组名称及图标，缺少图标时显示类别图标。内部标识用于匹配与保存。所选项停用或不再可用时停止并提示重选，不自动改选其他组。

| 操作 | 交给原助理的内容 | 处理方式 |
| --- | --- | --- |
| AI 拟回复 | 原帖、所选评论、公开或私信、选填的业务说明和摘录。私信只针对原帖作者。 | 经确认后走本地模型网关，返回判断依据和三条候选。手动采用后才改草稿。 |
| 采集后分析 | 授权范围内的匹配度判断和评论建议，仅附加任务明确选中的资料。 | 按每次 AI 上限处理。先判断匹配度，再优先分析有意向词的评论。只推高、中匹配时，未判断和低匹配的独立帖子留在稍后跟进。 |
| 问助手 | 用户审阅并可编辑的引用，包含帖子、选中对象、渠道和当前草稿。 | `ui/message` 交给原会话的 Agent SDK，沿用其模型与已授权限，答复留在原会话。 |

本地网关统一处理账号和路由，实际模型可能由远程服务提供。插件不接触网关凭证。参考资料来自本地导入的摘录，不代表访问了完整的在线知识库。提醒模式不调用平台或模型。

## 采集与定时

- 每组最多 10 个对象。支持关键词、排除词、已知账号主页与指定原帖 HTTPS 链接。抖音号精确校验，昵称仅接受唯一同名结果。视频号需完整 `@finder` 标识，公众号优先用 `gh_` 标识。抖音指数用关键词选题，评论数下限须为 0。先按平台顺序取前 5、10、20、30 或 50 条，再筛选日期和互动数。指定帖子跳过筛选。缺少日期或统计时可选不限时间、数量填 0。
- 默认只取帖子。可选每帖 20、50、100、200 条主评论或全量。勾选楼中楼后补取可用的子回复，每帖总计最多 1,200 条。昵称解析、帖子、评论及楼中楼分别消耗查询次数。每次最多 200 页，AI 分析最多 100 次，默认上限分别为 30 页、10 次，AI 默认关闭。模型网关可能在格式不受支持时按原规则回退 JSON 模式，分析次数不能直接当作计费请求次数。费用以平台和模型账单为准。
- 「立即运行一次」只执行用户本次确认的范围。「到点提醒」标记待确认。「自动采集」按确认的范围后台运行。支持每天、周一至周五和从零时起按小时间隔运行。每天最多 12 个不同时间点，绑定本机时区。执行需要原助理定时任务服务运行，无需持续开着插件窗口。
- 宿主回读和本地任务的绑定记录需一致。组织、账号、插件版本、工作目录、权限、采集范围、模型或排期变化后重新核验。宿主已保存而插件无法写入时先暂停并核对记录。恢复旧版计划前从插件重新确认。
- 原助理「定时任务」管理启停和运行历史。插件中可以停止本次运行、查看最近 30 条记录，暂停后再修改或移除。已发出的外部请求不能撤回。达到用量上限时保留已写入部分。去重以平台、帖子和评论标识为准。后续采集再次遇到未分析的评论时可以补做。

## 现有网关数据源

原助理按当前账号的远程 MCP 目录核对精确成员、可用状态、实时参数与权限。`iyw_social_sources` 只核对搜索工具。实际读取还需具备相应成员权限。`iyw_social_read` 限定为经核验的官方社媒插件及其组织副本。目录来自 `iyw-mcp-gateway/configs/social/tikhub-tools.json` 和同目录的 `disabled-tools.json`。页面没有通用工具转发权限。

| 场景 | 网关成员 | 业务参数 | 可用分页字段 |
| --- | --- | --- | --- |
| 抖音关键词 | `douyin_search_fetch_video_search_v2` | `keyword` | `cursor`、`search_id`、`backtrace` |
| 抖音指数 | `douyin_index_fetch_item_query` | `query` | 单次结果 |
| 抖音号 | `douyin_web_handler_user_profile_v2` | `unique_id` | 结果须匹配请求账号 |
| 抖音昵称 | `douyin_search_fetch_user_search_v2` | `keyword` | 仅核对当前页 |
| 抖音账号 | `douyin_web_fetch_user_post_videos` | `sec_user_id` | `max_cursor` |
| 抖音分享链接 | `douyin_web_fetch_one_video_by_share_url` | `share_url` | 单次结果 |
| 抖音原帖 | `douyin_web_fetch_one_video_v2` | `aweme_id` | 单次结果 |
| 抖音主评论 | `douyin_web_fetch_video_comments` | `aweme_id` | `cursor` |
| 抖音楼中楼 | `douyin_web_fetch_video_comment_replies` | `item_id`、`comment_id` | `cursor` |
| 小红书关键词 | `xiaohongshu_app_v2_search_notes` | `keyword` | `page`、`search_id`、`search_session_id` |
| 小红书昵称 | `xiaohongshu_app_v2_search_users` | `keyword` | 仅核对当前页 |
| 小红书账号 | `xiaohongshu_app_v2_get_user_posted_notes` | `user_id` | `cursor` |
| 小红书分享链接 | `xiaohongshu_app_v2_get_image_note_detail` | `share_text` | 单次结果 |
| 小红书原帖 | `xiaohongshu_app_v2_get_image_note_detail` | `note_id` | 单次结果 |
| 小红书主评论 | `xiaohongshu_app_v2_get_note_comments` | `note_id` | `cursor`、`index` |
| 小红书楼中楼 | `xiaohongshu_app_v2_get_note_sub_comments` | `note_id`、`comment_id` | `cursor`、`index` |
| 视频号关键词 | `wechat_search_v2_fetch_search_videos` | `keyword` | `cursor` |
| 视频号账号 | `wechat_channels_v2_fetch_user_videos` | `username` | `last_buffer` |
| 视频号分享链接 | `wechat_channels_v2_fetch_video_detail` | `share_url` | 单次结果 |
| 视频号原帖 | `wechat_channels_v2_fetch_video_detail` | `object_id` | 单次结果 |
| 视频号评论与楼中楼 | `wechat_channels_v2_fetch_video_comments` | `object_id`、`comment_id（楼中楼）` | `last_buffer` |
| 公众号关键词与昵称 | `wechat_search_v2_fetch_search` | `keyword` | `cursor` |
| 公众号账号 | `wechat_mp_v2_fetch_account_articles` | `username` | `offset` |
| 公众号原帖 | `wechat_mp_v2_fetch_article_detail` | `url` | 单次结果 |
| 公众号主评论 | `wechat_mp_v2_fetch_article_comments` | `url` | `buffer` |
| 公众号楼中楼 | `wechat_mp_v2_fetch_comment_replies` | `url`、`content_id` | `offset` |

目录可见只表示可发现工具。真实验证时分开记录各平台的关键词、账号、原帖、主评论和楼中楼，不得用目录、回放或另一个操作的成功代替。失败时先核对该次执行记录。网关已接受的请求可能计费。正式采集还需在宿主核对授权、排期、取消、写入结果与重开。

抖音搜索只读取视频卡片，沿用服务端返回的游标。兼容旧插件的分页格式。微信类工具请求精简响应。公众号搜索复用微信综合搜索，按文章或账号指定类型。文章链接只保留原文识别参数，内嵌回复保留所属主评论。视频号楼中楼使用评论工具的 `comment_id`。昵称重名或无法唯一识别时，请使用主页或账号标识。平台缺少必要字段、评论所属帖子不符或分页停滞时，保留已保存结果。结果不明确时不自动重放，先核对调用记录。

## 文件兼容与本地数据

- 可手动粘贴原帖正文和可选的公开链接。原版 v0.6 可同时选择 `dy_videos.json` 和 `dy_comments.json`。可选 `annotations.json`、`oneshot.json`、`replies.json`、`hooks.json`、`scripts.json`。旧版标注按同帖唯一全名或唯一的 14 字昵称前缀关联，跳过歧义项。话术、知识库摘录和图谱线索保存在本地，只提交明确选择的部分。
- 非输入状态下可用 J / K 切换帖子，1 / 2 / 3 采用前三条公开回复建议。覆盖手写草稿前确认，支持还原和撤销替换。最多保留 30 条本地发送标记。价格、承诺或联系方式提示仅作为人工复核提醒。
- 导出包含帖子、评论、标注、建议和草稿。请按业务资料要求保管。导入同一帖子时补充缺少的评论，保留已有草稿。备份不包含模型偏好、参考库、可执行采集设置或定时授权。插件包不携带业务数据。
- 正式页面在 `IYW_PLUGIN_DATA_DIR/inbox/leads.json` 按账号与发行标识隔离，采用版本核对与原子替换。最多 200 个任务、1,500 条帖子、每帖 1,200 条评论，总计 6 MB。不同字段可自动合并。同一内容冲突时先导出当前改动，再重新载入。
- 离线 HTML 可用 `#sources` 直达采集页。仅当前页面有效，关闭前请导出。离线预览不加载远程封面，不查询网关或调用模型。用户主动点击原帖时由浏览器打开平台链接。

## 从 iyw-claw 仓库根目录制包

```powershell
node plugins/social-leads/preview.mjs <预览输出目录>
node plugins/social-leads/package.mjs <未使用的候选包父目录>
node plugins/social-leads/package.mjs <未使用的正式包父目录> <已核验的最低宿主发行版本>
```

制包调用内置 `plugin-creator` 的原生导入器和准备声明校验器。运行时仅依赖 Node 内置模块。用目录内根级的 `.iyw-plugin.json` 及相关文件上传，保留隐藏文件。候选包缺少 `minClientVersion` 时仅供接入审阅。正式发行前核验最低客户端、真实账号授权、各平台查询及计费、受限组织可见性、恢复与导出。禁止使用开发版或设计稿的版本号推算最低版本。

定向发布使用原标识 `iyw-social-leads` 和目标组织彩虹 ID 列表。后台为每个组织生成一条发行记录。升级时在该记录上选择新版原包。仅支持私有或指定组织，禁止全市场。 市场图标可使用随附的 `social-leads.svg`，通过现有管理台的图标地址配置。

## 本机浏览器预览（开发用）

只运行自己制好的可信候选目录。先制包，再从 iyw-claw 仓库根目录启动本机预览宿主。

```powershell
node plugins/social-leads/studio.mjs --package "<候选包父目录>/iyw-social-leads" --profile "<本机独立预览目录>"
```

预览宿主直接加载包中的 MCP 资源和插件运行时。就绪后双击预览目录内的 `studio.url`。宿主仅监听回环地址，停止进程或连续 12 小时无请求后退出。重启时沿用同一预览目录，使用新生成的快捷方式。

如需首开导入旧版数据，可追加 `--import "<v0.6 的 data 目录>" --label "<任务名>"`。该启动参数需要上文所列的两个主文件，其他五个可选，只在空库时导入，已有预览记录保留。封面读取相邻的 `assets/covers`。个人资料保存在预览目录的 `preview-data/inbox/leads.json`，不要分发预览目录或快捷方式。预览不连接正式账号、网关、模型或定时服务，「问助手」仅提供编辑和复制引用。

可选 `--catalog "<原助理数据目录>/model-catalog.json"`。仅读取模型 ID、展示名及结构化输出标志，为预览提供可保存的模型选择。它是本机目录快照，不能证明已获得在线权限。真实路由组需由当前登录账号下发。预览设置单独保存，不会修改正式客户端。
