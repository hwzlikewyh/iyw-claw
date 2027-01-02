import { App } from "@modelcontextprotocol/ext-apps"
import { version } from "../../.iyw-plugin.json"

export function createCanvasApp() {
  return new App({ name: "Infinite Canvas", version }, { availableDisplayModes: ["inline", "fullscreen"] })
}
