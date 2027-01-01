// 仅修改用于编译的独立副本，保留上游原始检出目录。
import { readFileSync, realpathSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { replaceOnce } from "../patches.mjs"

const ui = "packages/openfilm/studio/ui/"
const body = (path) => readFileSync(path, "utf8").replaceAll("\r\n", "\n")
const brand = "原助理剪辑台"
function index(s) {
  const icon = s.split("\n").find((l) => l.startsWith('<link rel="icon"'))
  if (!icon) throw Error("Studio page icon has changed")
  const page = replaceOnce(
    s,
    icon,
    '<meta name="application-name" content="' + brand + '">'
  )
  return replaceOnce(
    page,
    "<title>OpenFilm Studio</title>",
    "<title>" + brand + "</title>"
  )
}

function bar(s) {
  const start = "{!studioHost && <Tooltip label={t('desktop.webLimited')}"
  const from = s.indexOf(start),
    to = s.indexOf("<UpdateButton />", from)
  if (from < 0 || to < from) throw Error("Studio header has changed")
  const label =
    '<span data-iyw-editor="" className="text-[12px] font-medium text-[var(--text-muted)]">{navigator.language.startsWith("zh") ? "剪辑台" : "Editor"}</span>'
  return replaceOnce(s, s.slice(from, to), label)
}

function menu(s) {
  const importLogo = "import { BrandLogo } from './BrandLogo';"
  const clip = replaceOnce(
    s,
    importLogo,
    "import { Clapperboard } from 'lucide-react';"
  )
  return replaceOnce(
    clip,
    "<BrandLogo size={15} />",
    "<Clapperboard size={16} aria-hidden />"
  )
}

function side(s) {
  const cards =
    "{studioHost ? null : <DesktopCard />}\n        <NewsCard />\n        <VersionCard />"
  const credit =
    '<div className="px-3 py-2 text-[12px] text-[var(--text-muted)]">{language.startsWith("zh") ? "原助理剪辑台" : "IYW Editor"}<div className="mt-1 text-[11px]">OpenFilm 0.6.4</div></div>'
  return replaceOnce(s, cards, credit)
}

function samples(s) {
  for (const sound of ["score.mp3", "sea.mp3"])
    s = replaceOnce(s, ", versions: ['" + sound + "']", "")
  return s
}

const pages = {
  [ui + "index.html"]: index,
  [ui + "src/shell/top-bar.tsx"]: bar,
  [ui + "src/components/AppMenu.tsx"]: menu,
  [ui + "src/components/ProjectsSidebar.tsx"]: side,
  [ui + "src/components/ProjectTitle.tsx"]: (s) =>
    replaceOnce(
      s,
      "const label = name || t('project.untitled');",
      "const label = (name && !/^openfilm-project-[a-f0-9]{16}$/.test(name)) ? name : t('project.untitled');"
    ),
  [ui + "src/lib/project-sources.ts"]: (s) =>
    replaceOnce(
      s,
      "warmCommunityMedia(); void sourcesApi.examples().then(() => warmCommunityMedia()); void sourcesApi.featured(); void sourcesApi.skills(null);",
      "void sourcesApi.skills(null);"
    ),
  "plugins/canvas/src/lib/canvas-templates.ts": samples,
}

const [src, copy] = process.argv.slice(2)
if (!src || !copy || realpathSync(src) === realpathSync(copy))
  throw Error("ui.mjs <original> <separate-build-copy>")
const edits = []
for (const [name, edit] of Object.entries(pages)) {
  const source = body(join(src, name)),
    target = join(copy, name)
  if (realpathSync(target) === realpathSync(join(src, name)))
    throw Error("Studio input must be separate")
  const text = edit(source),
    current = body(target)
  if (current === text) continue
  if (current !== source) throw Error("Unexpected changes in " + name)
  edits.push({ target, text })
}
for (const { target, text } of edits) writeFileSync(target, text)
console.log("Studio editor sources", edits.length)
