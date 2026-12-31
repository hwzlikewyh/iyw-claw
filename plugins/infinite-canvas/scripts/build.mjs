import { mkdir, readFile, readdir, writeFile } from "node:fs/promises"
import { rm } from "node:fs/promises"
import { build as buildRuntime } from "esbuild"
import { build as buildWorkbench } from "vite"
import { dirname, extname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

const root = fileURLToPath(new URL("..", import.meta.url))
const entry = resolve(root, "runtime/src/main.ts")
const output = resolve(root, "runtime/dist/infinite-canvas-mcp.mjs")
const workbenchDirectory = resolve(root, "widget/.workbench-dist")
const rebuildWorkbench = process.env.INFINITE_CANVAS_SKIP_WORKBENCH_BUILD !== "1"
await mkdir(dirname(output), { recursive: true })
await buildRuntime({ entryPoints: [entry], outfile: output, bundle: true, platform: "node", target: "node20", format: "esm", packages: "bundle", sourcemap: false, banner: { js: "// Generated deterministic runtime bundle.\n" } })
if (rebuildWorkbench) await buildWorkbench({ configFile: resolve(root, "widget/vite.config.ts") })
const widget = await inlineWorkbench(workbenchDirectory)
const widgetPath = resolve(root, "widget/dist/infinite-canvas-widget.html")
await mkdir(dirname(widgetPath), { recursive: true })
await writeFile(widgetPath, widget, "utf8")
if (rebuildWorkbench) await rm(workbenchDirectory, { recursive: true, force: true })
const bytes = (await readFile(output)).byteLength
console.log(JSON.stringify({ runtime: output, runtimeBytes: bytes, widget: widgetPath }, null, 2))

async function inlineWorkbench(directory) {
  const html = await readFile(join(directory, "workbench.html"), "utf8")
  const names = await readdir(join(directory, "assets"))
  const javascript = names.find((name) => extname(name) === ".js")
  const stylesheet = names.find((name) => extname(name) === ".css")
  if (!javascript || !stylesheet) throw new Error("workbench bundle is incomplete")
  const [script, styles] = await Promise.all([
    bundleWorkbenchScript(),
    readFile(join(directory, "assets", stylesheet), "utf8"),
  ])
  const embeddedScript = await inlineModelIcons(script)
  const scriptTag = html.match(/<script[^>]+src="([^"]+)"[^>]*><\/script>/)
  const styleTag = html.match(/<link[^>]+stylesheet[^>]+href="([^"]+)"[^>]*>/)
  if (!scriptTag || !styleTag) throw new Error("workbench html does not reference its bundles")
  const result = html
    .replace(scriptTag[0], () => `<script type="module">${embeddedScript.replaceAll("</script>", "<\\/script>")}</script>`)
    .replace(styleTag[0], () => `<style>${styles}</style>`)
    .replace(/<link[^>]+modulepreload[^>]*>/g, "")
  return result
}

async function bundleWorkbenchScript() {
  // 保留动态 import 的延迟初始化，等待沙箱存储桥接完成后再执行工作台模块。
  const result = await buildRuntime({
    entryPoints: [resolve(root, "widget/src/boot.ts")],
    bundle: true, write: false, platform: "browser", format: "iife", target: "es2022", minify: true,
    alias: { "@": resolve(root, "vendor/infinite-canvas-web/src") },
    define: { "process.env.NODE_ENV": '"production"', "import.meta.env": "{}", __APP_VERSION__: '"0.20.0"', __APP_RELEASES__: "[]" },
    plugins: [{ name: "workbench-css-from-vite", setup(build) {
      build.onLoad({ filter: /\.css$/ }, () => ({ contents: "", loader: "js" }))
    } }],
  })
  return result.outputFiles[0].text
}

async function inlineModelIcons(source) {
  const directory = resolve(root, "vendor/infinite-canvas-web/public/icons")
  let result = source
  const icons = ["claude", "deepseek", "gemini", "glm", "grok", "openai", "doubao", "hailuo", "kling", "suno", "vidu"]
  for (const file of [...icons.map((name) => name + ".svg"), "wan.png"]) {
    const bytes = await readFile(join(directory, file))
    const mime = file.endsWith(".svg") ? "image/svg+xml" : "image/png"
    const path = JSON.stringify("/icons/" + file)
    if (!result.includes(path)) throw new Error("missing model icon " + file)
    result = result.replaceAll(path, JSON.stringify("data:" + mime + ";base64," + bytes.toString("base64")))
  }
  return result
}
