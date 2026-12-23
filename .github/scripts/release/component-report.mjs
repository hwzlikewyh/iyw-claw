import {
  appendFileSync,
  existsSync,
  readFileSync,
  writeFileSync,
} from "node:fs"
import { join } from "node:path"

const directory = "src-tauri/target/cargo-timings"
const report = join(directory, "cargo-timing.html")
const limit = 12

function csv(value) {
  const text = String(value ?? "")
  const safe = /^[=+@-]/.test(text.trimStart()) ? "'" + text : text
  return '"' + safe.replaceAll('"', '""') + '"'
}

// Cargo 的计时报告把默认库目标记为空串，不能据此判断主库被跳过。
function labelLibrary(unit) {
  if (unit.name === "iyw-claw" && unit.target === "")
    return { ...unit, target: "lib" }
  return unit
}

function desktopTimings(units) {
  const app = units.filter((unit) => unit.name === "iyw-claw")
  const binary = app.find((unit) => unit.target?.trim() === 'iyw-claw "bin"')
  if (!binary) return []
  const library = app.find((unit) => unit.target === "lib")
  const detail = library
    ? `主库编译 ${library.duration.toFixed(1)} 秒`
    : "Cargo 未记录主库编译"
  return [
    `${detail}，最终程序编译和链接 ${binary.duration.toFixed(1)} 秒。`,
    "",
  ]
}

function writeReport(units) {
  const columns = ["name", "version", "target", "start", "duration", "features"]
  const rows = units.map((unit) =>
    columns.map((key) => csv(unit[key])).join(",")
  )
  writeFileSync(
    join(directory, "components.csv"),
    [columns.join(","), ...rows, ""].join("\n")
  )
  const totals = new Map()
  for (const unit of units) {
    const label = `${unit.name} ${unit.version}`
    totals.set(label, (totals.get(label) || 0) + unit.duration)
  }
  const ranked = [...totals].sort((left, right) => right[1] - left[1])
  const summary = [
    `### ${process.env.BUILD_TARGET} 编译耗时`,
    ...desktopTimings(units),
    `Cargo 记录了 ${units.length} 个编译单元，覆盖 ${totals.size} 个包版本。完整明细见 components.csv。`,
    "同一包的各单元耗时相加，包含并行时间。",
    "",
    "| 包和版本 | 累计秒数 |",
    "| --- | ---: |",
    ...ranked
      .slice(0, limit)
      .map(([label, seconds]) => `| ${label} | ${seconds.toFixed(1)} |`),
    "",
  ]
  appendFileSync(process.env.GITHUB_STEP_SUMMARY, summary.join("\n"))
}

if (existsSync(report)) {
  const html = readFileSync(report, "utf8")
  const data = html.match(
    /const UNIT_DATA\s*=\s*(\[[\s\S]*?\]);\s*const CONCURRENCY_DATA/
  )
  if (!data) throw Error("Unrecognized Cargo timings report")
  writeReport(JSON.parse(data[1]).map(labelLibrary))
}
