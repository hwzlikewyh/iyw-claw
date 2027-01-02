import {
  compareSemVer,
  isValidSemVer,
} from "@/components/skills/skill-market-semver"
import type { PluginPanelChoice } from "@/lib/plugin-panel"

// 仅适配发行时还没有工作台命名约定的页面。新插件使用 workbench-*，无需登记。
// 市场 ID 使用字符串，避免长整数被 JS 舍入。相同面板的编辑、提交、导出等工具不作为启动入口。
const pages = [
  ["351221104979378176", "cowart", "cowart-canvas", "project", "0.1.30"],
  [
    "352031707039514624",
    "infinite-canvas",
    "infinite-canvas",
    "project",
    "0.0.0",
  ],
  [
    "377431653188091904",
    "iyw-spreadsheets",
    "app-spreadsheets-open-document",
    "page",
    "0.2.10",
  ],
  [
    "377431784356560896",
    "iyw-presentations",
    "app-presentations-open-document",
    "page",
    "0.2.10",
  ],
  ["377431319556374528", "iyw-pdf", "app-pdf-open-document", "page", "0.2.11"],
  [
    "377431238639861760",
    "iyw-documents",
    "app-documents-open-document",
    "page",
    "0.2.10",
  ],
  [
    "381740508124962816",
    "iyw-excalidraw",
    "app-excalidraw-open-diagram",
    "project",
    "0.3.8",
  ],
  [
    "377446808793890816",
    "iyw-pdfcraft",
    "app-editor-open-editor",
    "project",
    "0.1.1",
  ],
  [
    "377446218852450304",
    "iyw-image-editor",
    "app-editor-open-editor",
    "project",
    "0.1.1",
  ],
  [
    "381740418362662912",
    "iyw-gridcraft",
    "app-gridcraft-open-editor",
    "project",
    "0.2.7",
  ],
  [
    "381740545978556416",
    "iyw-wordcraft",
    "app-wordcraft-open-editor",
    "project",
    "0.2.7",
  ],
  [
    "381740594032697344",
    "iyw-deckcraft",
    "app-deckcraft-open-editor",
    "project",
    "0.2.7",
  ],
  [
    "381740650362200064",
    "iyw-designcraft",
    "app-designcraft-open-editor",
    "project",
    "0.2.7",
  ],
  [
    "381740702749057024",
    "iyw-cadcraft",
    "app-cadcraft-open-editor",
    "project",
    "0.2.7",
  ],
  [
    "381740743098261504",
    "iyw-soundcraft",
    "app-soundcraft-open-editor",
    "project",
    "0.2.7",
  ],
  [
    "381740783330025472",
    "iyw-vectorcraft",
    "app-vectorcraft-open-editor",
    "project",
    "0.2.7",
  ],
] as const

function legacyPage(app: PluginPanelChoice) {
  if (!isValidSemVer(app.version)) return
  return pages.find(
    ([id, slug, key]) =>
      id === app.pluginId && slug === app.pluginSlug && key === app.appKey
  )
}

export function legacyPageMode(app: PluginPanelChoice) {
  const page = legacyPage(app)
  return page && compareSemVer(app.version, page[4]) >= 0 ? page[3] : null
}

// 只给已获准的旧版入口提示更新。保留会话和市场用法，不把提示当成可启动的页面。
export function legacyPageUpdate(app: PluginPanelChoice) {
  if (!["context_required", "available"].includes(app.state)) return
  const page = legacyPage(app)
  if (!page || compareSemVer(app.version, page[4]) >= 0) return
  return { app, mode: page[3], minimum: page[4] }
}
