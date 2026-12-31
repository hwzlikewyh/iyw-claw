import { replaceOnce } from "../patches.mjs"

function client(s) {
  const check = "/api/health`, { signal: AbortSignal.timeout(ms) }"
  s = replaceOnce(
    s,
    check,
    check.replace("{ signal:", "{ redirect: 'error', signal:")
  )
  const ask = "/api/open`, {\n    method: 'POST',"
  s = replaceOnce(s, ask, ask + " redirect: 'error',")
  const init =
    "export async function ensureStudio(say = () => {}, { fresh = false } = {}) {"
  const loopback =
    "if (run && /^http:\\/\\/127\\.0\\.0\\.1:[0-9]+$/.test(run.origin)) {"
  const readHealth = "\n    const said = await health(run.origin);"
  s = replaceOnce(s, "if (run) {" + readHealth, loopback + readHealth)
  s = replaceOnce(
    s,
    "if (said) return { ...run,",
    "if (said?.home === createHash('sha256').update(studioHome()).digest('hex')) return { ...run,"
  )
  s = replaceOnce(
    s,
    init,
    init +
      '\n  const { withStudioStartLock } = await import("../src/fusion-start-lock.mjs");\n' +
      "  return withStudioStartLock(studioHome(), () => startOrReuse(say, fresh));\n}\n" +
      "async function startOrReuse(say, fresh){"
  )
  // 不替换已有进程。旧会话关闭后，下次打开自然使用新版本。
  return replaceOnce(
    s,
    "if (found && !fresh && !olderThanThis(found.version)) return found;",
    'if (found) { if(olderThanThis(found.version)) say("当前项目仍在使用旧版剪辑台，退出后再打开可使用新版本。"); return found; }'
  )
}

function offline(s) {
  const start = s.indexOf("    /* what the Community's first page reads")
  const end = s.indexOf("    mkdirSync(studioHome()", start)
  const prefetch = s.slice(start, end)
  if (start < 0 || end < 0 || !prefetch.includes("autoUpdateSkills(catalog)"))
    throw Error("Studio discovery changed")
  s = replaceOnce(s, prefetch, "")
  s = replaceOnce(
    s,
    "if (advertise) listenToCommunity();",
    "if (advertise && !process.env.OPENFILM_NO_UPDATE_CHECK) listenToCommunity();"
  )
  return replaceOnce(
    s,
    "void autoUpdateSkills(catalog).catch(() => {});",
    "if (!process.env.OPENFILM_NO_UPDATE_CHECK) void autoUpdateSkills(catalog).catch(() => {});"
  )
}

function film(s) {
  const install = s.slice(
    s.indexOf("/** The first run on a machine"),
    s.indexOf("/**\n * Run the film's")
  )
  if (!install.includes("installChromium(say, run)"))
    throw Error("Studio render install changed")
  s = replaceOnce(s, install, "")
  const retry = s.slice(
    s.indexOf("    try { return await once(); } catch (e) {"),
    s.indexOf(
      "\n  } catch (e) {",
      s.indexOf("await installChromium(say, run);")
    )
  )
  if (!retry.includes("await installChromium"))
    throw Error("Studio render retry changed")
  s = replaceOnce(s, retry, "    return await once();")
  s = replaceOnce(
    s,
    "import { dirname, join, resolve }",
    "import { join, resolve }"
  )
  s = replaceOnce(s, "import { spawn, spawnSync }", "import { spawnSync }")
  s = replaceOnce(s, "import { createRequire } from 'node:module';\n", "")
  return replaceOnce(
    s,
    "import { nodeProgram } from 'openfilm/node-program';\n",
    ""
  )
}

function server(s) {
  s = offline(s)
  const update =
    "if (parts[0] === 'update' && parts.length === 1 && req.method === 'POST') {"
  s = replaceOnce(
    s,
    update,
    update +
      '\n      if (process.env.OPENFILM_NO_UPDATE_CHECK) return json(res,409,{error:"请通过原助理插件市场更新。",code:"app"});'
  )
  const active =
    "return json(res, 200, { project: await markOpened(project.id) });"
  s = replaceOnce(
    s,
    "import { whenFree, writingFor, writingSession }",
    "import { writeAtomic, whenFree, writingFor, writingSession }"
  )
  return replaceOnce(
    s,
    active,
    [
      "const selected = await markOpened(project.id);",
      'const binding=join(studioHome(),"fusion-project.json");',
      "if(existsSync(binding)) {",
      '  const prior=JSON.parse(readFileSync(binding,"utf8"));',
      "  await writeAtomic(binding,JSON.stringify({...prior,project:selected.path}));",
      "}",
      "return json(res,200,{project:selected});",
    ].join("\n")
  )
}

function open(s) {
  const marker =
    "mkdirSync(join(project.path, '.openfilm'), { recursive: true });"
  s = replaceOnce(
    s,
    marker,
    [
      'const {writeAtomic}=await import("../studio/server/atomic.mjs");',
      'const {readFileSync, realpathSync}=await import("node:fs");',
      'const binding=join(process.env.OPENFILM_HOME,"fusion-project.json");',
      'const workspace=existsSync(binding)?JSON.parse(readFileSync(binding,"utf8")).workspace:realpathSync(cwd);',
      "await writeAtomic(binding,JSON.stringify({workspace,project:project.path}));",
      marker,
    ].join("\n")
  )
  s = replaceOnce(
    s,
    "pages ? '         already open in a browser, now showing this project: open nothing more'",
    'process.env.OPENFILM_SHARED_HOME ? "         已连接原助理剪辑台" : pages ? "         already open"'
  )
  return replaceOnce(
    s,
    "Studio   $" + "{url}",
    "Studio   $" + '{process.env.IYW_STUDIO_SKILL ? "已在原助理内打开" : url}'
  )
}

function cli(s) {
  const install = s.slice(
    s.indexOf("  async function installChromium()"),
    s.indexOf("  const FFMPEG_HELP")
  )
  if (!install.includes("chromium-headless-shell"))
    throw Error("Studio CLI install changed")
  s = replaceOnce(
    s,
    install,
    '  async function installChromium() { throw Error("请安装 Edge、Chrome 或当前版本的 Playwright Chromium。"); }\n'
  )
  s = replaceOnce(
    s,
    "if (cmd === 'open') {",
    "if (cmd === 'open' && !process.env.OPENFILM_SHARED_HOME) {"
  )
  return replaceOnce(
    s,
    "update: () => import('../studio/client.mjs').then((m) => m.updateOpenfilm((line) => console.error(line))),",
    'update: () => ({ok:true,lines:["请通过原助理插件市场更新。"]}),'
  )
}

function projects(s) {
  const move = s.slice(
    s.indexOf("  try {\n    if (!existsSync(to)) renameSync(from, to);"),
    s.indexOf("\n}", s.indexOf("else moveInto(from, to);"))
  )
  if (!move.includes("else moveInto(from, to);"))
    throw Error("Unexpected legacy migration")
  // 新旧目录同时存在时不使用上游合并覆盖逻辑。
  return replaceOnce(
    s,
    move,
    [
      '  if (!existsSync(join(from,"id")) && !existsSync(join(dir,"film.html"))) return;',
      "  settled.delete(dir);",
      '  if(lstatSync(to,{throwIfNoEntry:false})) throw Error("项目同时包含 .film 和 .openfilm，请先确认保留的项目目录。旧文件未改动。");',
      "  renameSync(from,to);",
      "  settled.add(dir);",
    ].join("\n")
  )
}

function browser(s) {
  const key =
    "const browser = await chromium.launch({ ...(channel ? { channel } : {}),"
  s = replaceOnce(
    s,
    key,
    "const launch = name => chromium.launch({ ...(name ? {channel:name} : {}),"
  )
  return replaceOnce(
    s,
    "    guard(browser, marker);",
    [
      '    const local = process.platform === "win32" ? ["msedge","chrome"] : ["chrome","msedge"];',
      "    const failures = [];",
      "    let browser;",
      "    for (const name of channel ? [channel] : [...local, null]) {",
      "      try { browser = await launch(name); break; }",
      '      catch(e) { failures.push((name ?? "chromium")+": "+String(e.message).split("\\n")[0]); }',
      "    }",
      '    if (!browser) throw Error("无法启动本机浏览器，请检查 Edge、Chrome 或 Playwright Chromium。"+failures.join(" / "));',
      "    guard(browser, marker);",
    ].join("\n")
  )
}

function main(s) {
  // 只索引当前打开项目，不在启动后自动遍历整个历史项目库。
  const auto = "advertise: true, onQuit: stop, indexMedia: true"
  if (s.split(auto).length !== 3) throw Error("Studio indexing changed")
  return s.replaceAll(auto, "advertise: true, onQuit: stop, indexMedia: false")
}

const transforms = {
  "studio/server/main.mjs": main,
  "plugins/film/lib/film-command.mjs": film,
  "studio/client.mjs": client,
  "studio/server/server.mjs": server,
  "src/open-command.mjs": open,
  "src/browser.mjs": browser,
  "src/project-folder.mjs": projects,
  "bin/openfilm.mjs": cli,
}

export function adaptFile(key, data) {
  const edit = transforms[key]
  return typeof edit === "function"
    ? Buffer.from(edit(data.toString("utf8").replaceAll("\r\n", "\n")))
    : data
}
