import { execFileSync } from "node:child_process"

const BASELINE = [11, 0, 0]

function exceedsBaseline(value) {
  const parts = value.split(".").map(Number)
  for (let index = 0; index < BASELINE.length; index += 1) {
    const part = parts[index] ?? 0
    if (part !== BASELINE[index]) return part > BASELINE[index]
  }
  return false
}

export function verifyMacOSDeployment(path) {
  const output = execFileSync("otool", ["-arch", "all", "-l", path], {
    encoding: "utf8",
  })
  const versions = output.split(/Load command \d+/).flatMap((command) => {
    if (/cmd LC_BUILD_VERSION\b/.test(command))
      return command.match(/\bminos\s+(\d+\.\d+(?:\.\d+)?)/)?.[1] ?? []
    if (/cmd LC_VERSION_MIN_MACOSX\b/.test(command))
      return command.match(/\bversion\s+(\d+\.\d+(?:\.\d+)?)/)?.[1] ?? []
    return []
  })
  if (!versions.length || versions.some(exceedsBaseline))
    throw new Error(
      `macOS binary must support 11.0: ${path}; deployment=${versions.join(",") || "missing"}`
    )
}
