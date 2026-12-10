import type { PluginAppResourceMeta } from "@/lib/api"
import { createPluginAppTeardown } from "./plugin-app-teardown"

export type JsonRpcId = string | number

export type PluginAppMessage = {
  jsonrpc: "2.0"
  id?: JsonRpcId
  method: string
  params?: unknown
}

export type PluginAppLaunch = {
  instanceId: string
  conversationId: number
  leaseToken: string
  nonce: string
  launchPayload?: unknown
}

type PluginAppResponse = {
  accepted: boolean
  result?: unknown
  error?: { code: number; message: string }
}

// 32 MB 模型经过 base64 编码后仍需完整传到应用，保持明确的传输上限。
const MAX_MESSAGE_BYTES = 64 * 1024 * 1024
const MAX_RESOURCE_BYTES = 8 * 1024 * 1024
export const PLUGIN_FAILURE_DETAIL_LIMIT = 1200
const METHODS = new Set([
  "initialize",
  "ui/initialize",
  "ui/open-link",
  "ui/download-file",
  "ui/message",
  "ui/request-display-mode",
  "ui/update-model-context",
  "ui/resource-teardown",
  "tools/call",
  "resources/list",
  "resources/read",
  "notifications/message",
  "ping",
  "ui/notifications/initialized",
  "ui/notifications/size-changed",
  "ui/notifications/sandbox-proxy-ready",
  "ui/notifications/request-teardown",
])
const HOST_METHODS = new Set([
  "ui/notifications/tool-input",
  "ui/notifications/tool-result",
  "ui/notifications/host-context-changed",
  "ui/resource-teardown",
  "ui/notifications/sandbox-resource-ready",
])

export class PluginAppBridge {
  private readonly onMessage: (
    message: PluginAppMessage
  ) => Promise<PluginAppResponse>
  private readonly onInitialized?: () => void
  private readonly onFailure?: () => void
  private port: MessagePort | null = null
  private initialized = false
  hasReceivedMessage = false
  private active = true
  private teardown = createPluginAppTeardown((message) => this.send(message))

  constructor(
    onMessage: (message: PluginAppMessage) => Promise<PluginAppResponse>,
    onInitialized?: () => void,
    onFailure?: () => void
  ) {
    this.onMessage = onMessage
    this.onInitialized = onInitialized
    this.onFailure = onFailure
  }

  attach(port: MessagePort): void {
    this.port?.close()
    this.port = port
    port.onmessage = (message) => void this.handleMessage(message.data)
    port.start()
  }

  send(message: Record<string, unknown>): boolean {
    if (!this.port || !withinLimit(message)) return false
    this.port.postMessage(message)
    return true
  }

  sendResourceReady(
    html: string,
    resourceMeta?: PluginAppResourceMeta
  ): boolean {
    if (!this.port || byteLength(html) > MAX_RESOURCE_BYTES) return false
    const message = {
      jsonrpc: "2.0",
      method: "ui/notifications/sandbox-resource-ready",
      params: { html, ...resourceMeta },
    }
    this.port.postMessage(message)
    return true
  }

  notify(message: Record<string, unknown>): boolean {
    return this.initialized && this.send(message)
  }

  requestTeardown(): Promise<boolean> {
    return this.initialized ? this.teardown.request() : Promise.resolve(true)
  }

  dispose(): void {
    this.teardown.dispose()
    this.active = false
    if (this.initialized) {
      this.send({
        jsonrpc: "2.0",
        id: `teardown-${Date.now()}`,
        method: "ui/resource-teardown",
        params: { reason: "host_unmount" },
      })
    }
    this.initialized = false
    const port = this.port
    this.port = null
    if (port) {
      globalThis.setTimeout(() => port.close(), 250)
    }
  }

  private async handleMessage(value: unknown): Promise<void> {
    if (!this.active || !withinLimit(value) || this.teardown.accept(value))
      return
    const request = parseMessage(value)
    if (!request) return
    this.hasReceivedMessage = true
    try {
      const response = await this.onMessage(request)
      if (!this.active) return
      if (
        response.error &&
        !this.initialized &&
        isInitialization(request.method)
      )
        this.onFailure?.()
      if (
        !response.error &&
        request.method === "ui/notifications/initialized"
      ) {
        this.initialized = true
        this.onInitialized?.()
      }
      if (request.id === undefined) return
      const sent = this.send(
        response.error
          ? { jsonrpc: "2.0", id: request.id, error: response.error }
          : { jsonrpc: "2.0", id: request.id, result: response.result ?? {} }
      )
      if (!sent) {
        this.send({
          jsonrpc: "2.0",
          id: request.id,
          error: {
            code: -32000,
            message: "Plugin app response exceeds the size limit",
          },
        })
      }
    } catch (error) {
      if (!this.active) return
      if (!this.initialized && isInitialization(request.method))
        this.onFailure?.()
      if (request.id === undefined) return
      this.send({
        jsonrpc: "2.0",
        id: request.id,
        error: {
          code: -32000,
          message:
            error instanceof Error
              ? error.message
              : "Plugin app request failed",
        },
      })
    }
  }
}

function isInitialization(method: string) {
  return [
    "ui/initialize",
    "ui/notifications/sandbox-proxy-ready",
    "ui/notifications/initialized",
  ].includes(method)
}

function parseMessage(value: unknown): PluginAppMessage | null {
  if (!value || typeof value !== "object" || !withinLimit(value)) return null
  const item = value as Record<string, unknown>
  if (item.jsonrpc !== "2.0" || typeof item.method !== "string") return null
  if (!METHODS.has(item.method)) return null
  if (
    item.id !== undefined &&
    typeof item.id !== "string" &&
    typeof item.id !== "number"
  ) {
    return null
  }
  return {
    jsonrpc: "2.0",
    id: item.id as JsonRpcId | undefined,
    method: item.method,
    params: item.params,
  }
}

function withinLimit(value: unknown): boolean {
  try {
    return (
      new TextEncoder().encode(JSON.stringify(value)).byteLength <=
      MAX_MESSAGE_BYTES
    )
  } catch {
    return false
  }
}

function byteLength(value: string): number {
  return new TextEncoder().encode(value).byteLength
}

export function buildPluginAppProxyDocument(
  resourceMeta?: PluginAppResourceMeta
): string {
  const methods = JSON.stringify([...METHODS, ...HOST_METHODS])
  const sources = (values?: string[], local = false) =>
    (values ?? [])
      .filter(
        (value) =>
          (/^https:\/\//i.test(value) ||
            (local && ["data:", "blob:"].includes(value))) &&
          !/[\s<>"']/.test(value)
      )
      .join(" ")
  const resources = sources(resourceMeta?.csp?.resourceDomains, true)
  const wasm =
    resourceMeta?.csp?.wasmUnsafeEval === true ? "'wasm-unsafe-eval'" : ""
  // 面板以 srcdoc 注入后文档 origin 为 opaque。WASM 编辑器把启动模块封装成 blob: URL 再动态 import，属于“外部”连接，必须在 connect-src 中显式放行；仅放行 blob:，不放开网络域。
  const policy = `default-src 'none'; style-src 'unsafe-inline' ${resources}; script-src 'unsafe-inline' ${wasm} ${resources}; img-src data: blob: ${resources}; font-src data: ${resources}; media-src data: blob: ${resources}; connect-src blob: ${sources(resourceMeta?.csp?.connectDomains) || "'none'"}; frame-src data: blob: ${sources(resourceMeta?.csp?.frameDomains)}; object-src 'none'; base-uri 'self' ${sources(resourceMeta?.csp?.baseUriDomains)};`
  return String.raw`<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${policy}"><style>html,body{height:100%;margin:0;overflow:hidden}</style><script>
const MAX=${MAX_MESSAGE_BYTES};
const RESOURCE_MAX=8*1024*1024;
const METHODS=new Set(${methods});
let port=null;
let frame=null;
function valid(value){
  try{
    if(!value||typeof value!=="object"||value.jsonrpc!=="2.0"||new TextEncoder().encode(JSON.stringify(value)).byteLength>MAX)return false;
    if(typeof value.method==="string")return METHODS.has(value.method);
    return (typeof value.id==="string"||typeof value.id==="number")&&("result" in value||"error" in value)
  }catch{return false}
}
function forward(value){if(port&&frame&&valid(value))frame.contentWindow?.postMessage(value,"*")}
function sanitize(error){try{return String(error?.message||error||"Unknown error").slice(0,${PLUGIN_FAILURE_DETAIL_LIMIT})}catch{return "Unknown error"}}
let failure=null;
let instanceId=null;
function sendFailure(){
  if(instanceId&&failure)window.parent.postMessage({type:"iyw-plugin-app-failure-detail",instanceId,detail:failure},"*");
}
function report(error){
  if(failure)return;
  failure=sanitize(error);
  sendFailure();
}
window.addEventListener("error",event=>report(event.error||event.message),true);
window.addEventListener("unhandledrejection",event=>report(event.reason),true);
function loadFrame(html,meta){
  if(frame||typeof html!=="string"||new TextEncoder().encode(html).byteLength>RESOURCE_MAX)return;
  frame=document.createElement("iframe");
  frame.setAttribute("sandbox","allow-scripts");
  const permissions=meta?.permissions&&typeof meta.permissions==="object"?meta.permissions:{};
  const allow=["camera","microphone","geolocation","clipboard-write"].filter(name=>Boolean(permissions[name==='clipboard-write'?'clipboardWrite':name])).join(";");
  if(allow)frame.setAttribute("allow",allow);
  frame.style.cssText="border:0;width:100%;height:100%;display:block";
  const csp=meta?.csp&&typeof meta.csp==="object"?meta.csp:{};
  const list=(key)=>Array.isArray(csp[key])?csp[key].filter(value=>typeof value==="string"&&(/^https:\/\//i.test(value)||(key==="resourceDomains"&&(value==="data:"||value==="blob:")))&&!/[\s<>"']/.test(value)):[];
  const connect=list("connectDomains");
  const resources=list("resourceDomains");
  const frames=list("frameDomains");
  const base=list("baseUriDomains");
  const sources=(fallback,values)=>values.length?values.join(" "):fallback;
  const remoteResources=resources.filter(value=>value!=="data:"&&value!=="blob:");
  const wasm=csp.wasmUnsafeEval===true?"'wasm-unsafe-eval'":"";
  // 编辑器面板会 import(blob:) 启动 WASM 模块；opaque origin 下同样按连接校验。
  const policy=["default-src 'none'","script-src 'unsafe-inline' "+wasm+" "+resources.join(" "),"style-src 'unsafe-inline' "+remoteResources.join(" "),"img-src data: blob: "+remoteResources.join(" "),"font-src data: "+resources.join(" "),"media-src data: blob: "+remoteResources.join(" "),"connect-src blob: "+sources("'none'",connect),"frame-src "+sources("'none'",frames),"object-src 'none'","base-uri 'self' "+base.join(" ")].join(";");
  frame.srcdoc='<meta http-equiv="Content-Security-Policy" content="'+policy+'">'+html;
  document.body.style.margin="0";
  document.body.appendChild(frame);
  window.addEventListener("message",event=>{
    if(event.source!==frame.contentWindow)return;
    if(event.data?.__iywPluginAppFailure)report(event.data.__iywPluginAppFailure);
    else if(port&&valid(event.data))port.postMessage(event.data);
  });
}
window.addEventListener("message",event=>{
  if(event.source!==window.parent||event.data?.type!=="iyw-plugin-app-init"||frame)return;
  port=event.ports[0]||null;
  if(!port)return;
  instanceId=event.data.instanceId;
  sendFailure();
  port.onmessage=event=>{
    const value=event.data;
    if(value?.method==="ui/notifications/sandbox-resource-ready")loadFrame(value.params?.html,value.params);
    else forward(value);
  };
  port.start();
  port.postMessage({jsonrpc:"2.0",method:"ui/notifications/sandbox-proxy-ready",params:{}});
});
</script>`
}
