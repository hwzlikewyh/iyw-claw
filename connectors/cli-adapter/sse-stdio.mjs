import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js"
import { SSEClientTransport } from "@modelcontextprotocol/sdk/client/sse.js"

const endpoint = new URL(process.env.IYW_SSE_URL)
if (endpoint.protocol !== "https:" || endpoint.username || endpoint.password)
  throw new Error("连接器需要 HTTPS 服务地址")

const headers = new Headers()
for (const [index, name] of JSON.parse(process.env.IYW_SSE_HEADER_NAMES).entries()) {
  const value = process.env[`IYW_SSE_HEADER_${index}`]
  if (typeof value !== "string") throw new Error("缺少已声明的连接器请求头")
  headers.set(name, value)
}

async function serviceFetch(input, options = {}) {
  const url = new URL(input instanceof Request ? input.url : input)
  if (url.origin !== endpoint.origin || url.username || url.password)
    throw new Error("连接器会话地址与已配置服务不一致")
  const requestHeaders = new Headers(options.headers)
  headers.forEach((value, key) => requestHeaders.set(key, value))
  return fetch(url, { ...options, headers: requestHeaders, redirect: "error" })
}

const remote = new SSEClientTransport(endpoint, {
  fetch: serviceFetch,
  eventSourceInit: { fetch: serviceFetch },
})
const local = new StdioServerTransport()
let closing = false
async function close(failed) {
  if (closing) return
  closing = true
  if (failed) {
    process.exitCode = 1
    console.error("SSE 连接中断，请检查服务地址、账号授权和网络")
  }
  await Promise.allSettled([remote.close(), local.close()])
}

// 保留初始化、通知、工具调用、取消及响应的先后顺序。
function forward(source, destination) {
  let pending = Promise.resolve()
  source.onmessage = (message) => {
    pending = pending.then(() => {
      if (!closing) return destination.send(message)
    }).catch(() => close(true))
  }
}
forward(local, remote)
forward(remote, local)
local.onclose = () => void close(false)
remote.onclose = () => void close(true)
remote.onerror = () => void close(true)
local.onerror = () => void close(true)
process.stdin.once("end", () => void close(false))
process.once("SIGTERM", () => void close(false))
try {
  await remote.start()
  if (!closing) await local.start()
} catch {
  await close(true)
}
