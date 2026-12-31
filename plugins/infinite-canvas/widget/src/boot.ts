import { App } from "@modelcontextprotocol/ext-apps"
import { AssetClient } from "./asset-client.js"
import { installModelGatewayAdapter } from "./upstream/model-gateway-adapter.js"
import { installPluginStorage } from "./upstream/plugin-storage.js"
import { installBlobFetch } from "./upstream/blob-fetch.js"
import type {} from "./upstream/host-bridge.js"
import "../../vendor/infinite-canvas-web/src/styles/globals.css"

async function start(): Promise<void> {
  const app = new App({ name: "Infinite Canvas", version: "0.1.24" }, { availableDisplayModes: ["inline", "fullscreen"] })
  const call = async (name: string, arguments_: Record<string, unknown>) => {
    const result = await app.callServerTool({ name, arguments: arguments_ }, { timeout: name === "download_infinite_canvas_image" ? 180_000 : 60_000 })
    const text = result.content.find((part) => part.type === "text")?.text
    if (result.isError || !text) throw new Error(text || "Canvas host request failed")
    return JSON.parse(text) as Record<string, unknown>
  }
  const assets = new AssetClient(call)
  const disposeBlobs = installBlobFetch()
  let flush: (() => Promise<void>) | undefined
  app.onteardown = async () => {
    await flush?.()
    assets.dispose()
    disposeBlobs()
    return {}
  }
  await app.connect()
  window.__IYW_CANVAS_BRIDGE__ = { app, assets }
  installModelGatewayAdapter(app)
  await installPluginStorage(app, assets)
  flush = (await import("@/plugin-main")).flushActiveCanvas
}

void start().catch((error: unknown) => {
  const root = document.getElementById("root")
  if (root) root.textContent = error instanceof Error ? error.message : "Infinite Canvas could not start"
})
