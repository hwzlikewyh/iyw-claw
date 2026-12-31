import { readFile, mkdir, writeFile } from "node:fs/promises"
import { resolve } from "node:path"
import { html } from "./source/page.mjs"

if (!process.argv[2]) throw Error("请提供预览文件的输出目录")
const directory = resolve(process.argv[2])
const offline = await readFile(new URL("./offline.js", import.meta.url), "utf8")
const source = await html(offline)
const icon = await readFile(new URL("./social-leads.svg", import.meta.url), "base64")
// 预览不加载网络资源，导入的帖子不会自动请求远程封面。
const policy = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'">`
const page = source.replace("<head>", "<head>\n" + policy)
  .replace("</head>", `<link rel="icon" href="data:image/svg+xml;base64,${icon}"></head>`)
  .replace("<title>社媒线索</title>", "<title>原助理 · 社媒线索 · 离线预览</title>")
  .replace("<header>", '<div class="offline"><strong>社媒线索 · 离线预览</strong><span>只保留在当前页面，请在关闭前导出。在线查询需在原助理内授权。</span></div>\n<header>')
await mkdir(directory, { recursive: true })
const path = resolve(directory, "原助理_社媒线索_离线预览.html")
await writeFile(path, page)
console.log(path)
