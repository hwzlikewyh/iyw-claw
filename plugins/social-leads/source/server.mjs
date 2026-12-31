import { createInterface } from "node:readline"
import { html } from "./page.mjs"
import { load, save } from "./storage.mjs"
import { processCollection } from "./collection.mjs"

const uri = "ui://social-leads/inbox.html"
const mimeType = "text/html;profile=mcp-app"
const name = "iyw-social-leads"
const version = "1.1.0"
const noArgs = { type: "object", properties: {}, additionalProperties: false }
const appOnly = { ui: { visibility: ["app"] } }
const origins = ["p3-byteindex-sign.byteimg.com", "p6-byteindex-sign.byteimg.com", "p9-byteindex-sign.byteimg.com",
  "p3.douyinpic.com", "p9.douyinpic.com", "sns-webpic-qc.xhscdn.com", "sns-img-qc.xhscdn.com", "mmbiz.qpic.cn"]
const resource = {
  uri, mimeType, name: "社媒线索", title: "社媒线索",
  _meta: { ui: { title: "社媒线索", permissions: { clipboardWrite: {} },
    csp: { resourceDomains: origins.map((host) => "https://" + host) } } },
}
const tools = [
  { name: "open_lead_inbox", description: "打开社媒线索作业台，不执行采集或发送操作。", inputSchema: noArgs,
    annotations: { readOnlyHint: true }, _meta: { ui: { resourceUri: uri, visibility: ["model", "app"] } } },
  { name: "read_lead_inbox", description: "读取当前账号的社媒线索。", inputSchema: noArgs,
    annotations: { readOnlyHint: true }, _meta: appOnly },
  { name: "scheduled_lead_page", description: "核对采集范围、记录运行进度并合并已授权的查询或分析结果。",
    inputSchema: { type: "object", properties: {
      task: { type: "string" }, ticket: { type: "string" }, plan: { type: "object" },
      operation: { type: "string", enum: ["inspect", "remind", "begin", "step", "finish", "stop"] },
      page: { type: "object" },
    }, required: ["task", "ticket", "plan", "operation"], additionalProperties: false },
    annotations: { readOnlyHint: false }, _meta: appOnly },
  { name: "save_lead_inbox", description: "按版本保存当前账号的社媒线索和回复草稿。",
    inputSchema: { type: "object", properties: { revision: { type: "integer", minimum: 0 },
      settings: { type: "object" },
      tasks: { type: "array", items: { type: "object" } }, posts: { type: "array", items: { type: "object" } } },
    required: ["revision", "tasks", "posts"], additionalProperties: false },
    annotations: { readOnlyHint: false }, _meta: appOnly },
]

async function call({ name, arguments: args }) {
  try {
    if (name === "open_lead_inbox") return { content: [{ type: "text", text: "请在社媒线索中选择或创建采集任务。" }] }
    if (name === "read_lead_inbox") return { content: [], structuredContent: await load() }
    if (name === "scheduled_lead_page") return { content: [], structuredContent: await processCollection(args) }
    if (name === "save_lead_inbox") return { content: [], structuredContent: await save(args) }
    throw Error("不支持的线索操作")
  } catch (error) {
    const text = error.code ? "无法访问当前账号存储，请检查权限和空间" : error.message
    return { isError: true, content: [{ type: "text", text }] }
  }
}

async function handle({ method, params }) {
  switch (method) {
    case "initialize": return { protocolVersion: params.protocolVersion, serverInfo: { name, version }, capabilities: { tools: {}, resources: {} } }
    case "ping": return {}
    case "tools/list": return { tools }
    case "resources/list": return { resources: [resource] }
    case "resources/templates/list": return { resourceTemplates: [] }
    case "resources/read":
      if (params.uri !== uri) throw Error("页面不存在")
      return { contents: [{ ...resource, text: await html() }] }
    case "tools/call": return call(params)
    default: throw Error("不支持的方法")
  }
}

for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  let id = null
  try {
    const request = JSON.parse(line)
    if (request.id == null) continue
    id = request.id
    const result = await handle(request)
    process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id, result }) + "\n")
  } catch {
    process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id, error: { code: -32602, message: "社媒线索请求无效" } }) + "\n")
  }
}
