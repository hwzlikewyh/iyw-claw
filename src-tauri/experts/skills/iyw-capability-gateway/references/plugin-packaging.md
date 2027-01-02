# 插件包制作、导入、准备、授权与运行

适用于IYW插件市场；上传协议见 [上传](market-upload.md)，公开／组织／个人分发见 [市场入口](capability-market.md)，宿主接口见 [对接](market-host-integration.md)。有当前启用的 plugin-creator 时按其作者流程制作；本页说明发布必须满足的IYW契约。

## v1与v2

| 版本 | 用途 | 运行方式 |
| --- | --- | --- |
| schemaVersion=1 | 可移植技能＋MCP连接器 | targets按已有契约为codex、claude_code；宿主注册组件 |
| schemaVersion=2 | HostGateway插件，带运行时、能力或MCP Apps | targets为iyw-claw；能力经宿主目录和权限执行 |

不要手工把v1的schemaVersion改2就称完成迁移。市场详情返回的plugin是服务端规范化结构（components为数组、含bindings和manifestDigest）；它不是可直接保存为原始 .iyw-plugin.json 的作者格式。

普通用户可用 `/skills/uploads/*` 上传 v1/v2 插件，当前登录态即可；文件逐个直传 TOS，完成后校验清单再提交。用户发布保留 user 身份，官方标识仍由管理员维护。

v2 组织分发的目标来自上传用户的组织身份；个人受众属于实际创建者。普通用户可以发布自己的 owner_private 包，不能借该字段转移给任意用户，详见[分发边界](capability-market.md)。

### v1最小包

```text
my-plugin/
  .iyw-plugin.json
  .codex-plugin/plugin.json
  .claude-plugin/plugin.json
  .mcp.json
  skills/my-skill/SKILL.md
```

三份清单的name／version保持一致；name与市场slug按作者校验器保持一致。Codex清单显式声明组件路径；Claude沿其既有发现规则。只保留实际存在的可选组件路径。

```json
{
  "schemaVersion":1,
  "name":"my-plugin",
  "version":"1.0.0",
  "targets":["codex","claude_code"],
  "components":{
    "skills":[{"key":"my-skill","path":"skills/my-skill","requiresConnectors":["docs"]}],
    "connectors":[{"key":"docs","serverKey":"docs"}]
  }
}
```

skills路径是skills/下的直接子目录，且含SKILL.md；serverKey与.mcp.json中的mcpServers名称准确对应；requiresConnectors引用本清单connector key。原生清单不能包含真实凭据。

### 原生插件导入v2

现有原生Codex／Claude插件若包含**已构建Node.js stdio MCP服务**，用内置plugin-creator的导入器；从该skill根运行：

```bash
node scripts/import-native-plugin.mjs --source <原生插件目录> --output <新的输出父目录> --min-client-version <已验证宿主发行SemVer>
```

需要Node.js≥22；导入器不覆盖已有输出。它运行获授权源包的MCP服务捕获tools/list、resources/list和界面资源，不调用业务登录、付费生成等工具。制品必须已构建并带齐运行依赖，不能假定目标机联网npm安装。

当前导入范围不含HTTP/SSE服务、任意shell、hooks／commands／agents和外部安装步骤；不是所有原生生态插件都兼容。导入跳过源.mcp.json、.env和私钥等敏感文件；认证变量保留为 ${ENV_NAME} 引用。

v2输出包禁止携带.codex-plugin/plugin.json、.claude-plugin/plugin.json和根.mcp.json；原生内容由导入器转换成HostGateway契约，不把源目录三份配置原样拷回输出。v1的“三份清单”规则不能套到v2。

正式上传交互v2插件必须声明minClientVersion，完整SemVer；不把当前开发版本猜为最低可用版本。门槛、platforms、准备声明参与不可变清单摘要，改变这些声明要发新版。

## v2声明需核对什么

按已有生成器／作者校验器生成，不手写未经验证的完整v2 schema：

- **runtime**：真实制品路径、入口、受支持运行时；不依赖安装后下载未知代码。
- **connector**：运行时和已捕获MCP工具／资源契约，key稳定。
- **capability**：实际工具绑定、输入schema、读写注解及调用归属。
- **app**：实际UI资源及关联工具；应用专属工具只能由关联界面调用。
- **permissions**：workspace.read／write、network.connectDomains／resourceDomains／frameDomains、host。只声明实际业务所需范围。
- **preparation**：每连接器的字符串参数和可选业务账号status／login／logout；参数默认值不包含秘密。

platforms支持windows／macos／linux的x86_64／aarch64及两种Win7组合；只列验证过的平台。targets是Agent支持，platforms是运行宿主平台，minClientVersion是宿主二进制门槛。

账号声明中的status必须绑定同一连接器的只读能力，发布声明和运行时工具注解都要满足只读要求。账号判断通过声明的JSON Pointer读取布尔值，不用任意成功字符串推断已登录；login／logout各自执行后仍要status确认。

## 工作台页面和定向分发

页面、样式与业务逻辑随插件包发布。默认像 OpenFilm 一样使用原助理主窗口整页，保留「更多」中的主动移窗。仅明确需要桌面自动开窗时在新键的模式后加 `window-`，如 `workbench-page-window-monitor`。社媒线索的旧键属于宿主兼容处理。不要为改窗口重命名已发布入口，也不要借用 OpenFilm 的本地服务。

表单处理中文选词结束，点保存时收齐输入框最终值。加号、回车和直接保存走同一套校验，超限保留输入，回读或重开核对已保存内容。工具结果保留打开入口，回看消息不再挂载另一份编辑器。

引用交给用户审阅后发到原会话的 Agent SDK。就地生成使用经批准的宿主本地网关。可在宿主允许时按账号选择模型或路由组。任务覆盖插件默认值，启用时记录确认的模型或组。后台采集复用原助理定时任务，分开确认提醒和自动执行。核对限定成员、参数、查询与模型上限，避免重复计费。工作台声明不继承已有插件的专属权限。

仅在已支持工作台的宿主使用 v2 页面键。`workbench-single-inbox` 适合长期处理同一队列，`workbench-project-studio` 在用户选定的父目录下建立独立项目，`workbench-page-overview` 使用当前标签展示页面。固定与首页由用户配置，保留原有市场、插件栏和会话入口。项目首页须选定具体项目。

技能描述要写清触发条件、输入来源、授权不足的处理和结果去向。连接器保留自身安装、业务授权和账号边界。页面私有读写工具使用 `_meta.ui.visibility` 限定为 `app`。通过已有网关读取资料时按当前目录核对成员、版本和 schema，不能把凭据传给页面。查询可能计费时先确认，结果不确定时不重放。

工作台允许多个项目同时运行。技能明确引用的项目、材料与输出去向。连接器沿用发起会话和实例的授权，切换页面后不重定向结果。处理成功、失败和待确认事项应可在收起执行过程后辨认。退出只处理目标实例，定时计划由原助理独立管理。

组织授权来自市场记录的 `audience`。同一 v2 原包可由管理台按组织发行副本，原包不要手写组织后缀。每个组织独立升级、撤回和恢复。固定项、强制分发策略和 Bot 邀请都不扩大范围。首次发行和版本升级均需核对最低宿主版本。

核对插件的市场记录、安装版本、技能组件和实际来源。星河直读中央目录，其他助手检查各自的技能投放。新旧宿主按能力协商，不能把残留目录、旧窗口回执或已过期的渠道授权当成可用。普通模型可按宿主目录指定渠道，路由组按组内策略选路。批量查询只并行独立对象，每页计入用量并独立保存。区分正常空页和部分完成，外部结果不明确时不得自动重放。

每个连接器的同一资源只显示一个入口，优先选择明确声明的工作台页面。不能依赖上一条工具结果才能初始化。首次发送前，与宿主约定支持草稿的编辑器仅从工具元数据读取 `iyw/draftId`。取得 `iyw/conversationId` 后接续原草稿且不覆盖已有文档。检查无身份拒绝、双项目隔离、随后关闭与重开。升级保留原市场记录、资源和键，核对宿主最低版本。

模型或路由组用可读名称与图标展示，内部绑定值不作界面文案。分别核验工具目录、真实读取、写入后重开和正式计划执行，回放不计在线成功。

## 作者验证

先核对实际项目文件工具和 `permissions.workspace` 的范围。权限变化需要重新核对授权。以受管 Node 验证 Windows 扩展路径、中文目录与越界拒绝。市场页、侧栏和会话启动都要核对工作目录、账号、草稿与正式会话的绑定。

按握手能力启用引用。缺少 `updateModelContext` 时不调用，只有 `message` 时先让用户确认，无发送能力时仍能使用本地功能。沙箱表单验证点击、回车和中文输入。资源就绪与首次操作要分别检查。切到后台执行一次真实操作，关闭时等写入和解绑，拒绝或超时后保留页面。重开后核对磁盘数据，其他项目不得出现该结果。

v1作者流程从plugin-creator根运行：

```bash
python3 scripts/validate_plugin.py <插件目录>
```

v2准备声明使用同skill中的校验器：

```bash
node scripts/validate_plugin_preparation.mjs <插件目录>
```

具体参数以校验器当前usage为准。原生导入器已经生成并捕获契约时，不使用仅适用于v1脚手架的校验器替代v2校验。校验目录结构和契约通过不等于真实业务登录／生成已通过。

上传整个输出插件目录，也可用 [目录上传脚本](market-upload.md) 从命令行计算清单并直传，无需文件夹选择框。去掉外层目录名后，.iyw-plugin.json 必须在清单根。v1 上传其合法原生清单和组件；v2 只上传转换后的 HostGateway 清单、技能、运行时和资源，不带禁止路径。packageType 明确为 plugin；两者均走用户上传接口。

## 安装后的五层准备

1. **安装**：按计划取得准确版本，校验字节、源文件树、清单摘要和组件后提交。
2. **配置**：在插件参数界面保存环境字符串；密钥由宿主安全存储，普通响应仅给configured状态。
3. **权限及开关**：授权当前项目／Agent所需权限，启用相关连接器；安装不会自动授予业务权限。
4. **业务账号**：用户明确发起login，打开验证过的地址；status确认登录，logout后再确认已退出。
5. **业务验证**：查到当前插件能力，读取完整schema，按实际授权调用；确认业务结果。

这些状态独立。未选项目、参数缺失、权限待批准、连接器关闭、依赖未准备、业务账号未登录都可能阻止工具；不能通过换命名空间、直接运行内部脚本绕过。

业务参数按当前账号、企业空间、项目和连接器隔离；保存变化后旧运行时和账号状态可能失效。已有秘密输入留空表示保留，明确clearKeys才清除；不要为“保存一次配置”反复要求用户输入原密钥。

读取准备信息后操作须带contextToken；项目、账号、版本、配置或权限变化导致旧token失效，应重新读取并重新显示当前上下文，不重放旧操作。

## 典型生命周期

| 意图 | 路线 | 完成证据 |
| --- | --- | --- |
| 首次发布 | 作者校验→uploads/init→直传→complete→回读 | 正确版本、packageType和audience |
| 公开市场发布 | global_market＋依赖全公开 | 目标用户可读并能取得安装计划 |
| 安装使用 | install-plan→ticket→校验→宿主安装→准备 | 目标项目／Agent可发现并使用能力 |
| 升级 | 新SemVer→新计划→安装→必要时重新授权 | 新版本已启用且旧结果不再覆盖 |
| 回退 | 本地版本列表→inspect→apply | 指定旧版本、依赖和准备状态真实恢复 |
| 修复旧安装 | recovery inspect→reviewToken→apply | 回执、摘要和账号范围一致 |
| 卸载 | remove inspect→apply→status | 影响范围明确，保留共享依赖，按选择处理账号数据 |
| 下架／私有化 | 修改云受众或管理员停用 | 云市场状态回读；不能等价为已卸载 |

未授权业务写入时只核对只读连接和能力发现。引用返回的能力ID和schema；不可从插件名／connector key拼接工具名。长期文件通过[交付流程](artifact-delivery.md)提供，临时签名URL不当永久文件链接。

来源：内置plugin-creator及其references/{plugin-json-spec,native-plugin-import,plugin-preparation-v2}.md；Fusion application/skill/plugin_manifest*.go；宿主commands/{skill_market,plugin_preparation,plugin_recovery}/与plugin_runtime/。
