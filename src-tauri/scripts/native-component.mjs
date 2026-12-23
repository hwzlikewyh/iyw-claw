import { createHash } from "node:crypto"
import {
  chmodSync,
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs"
import { dirname, join } from "node:path"
import { verifyHelperBinary } from "./xinghe-worker-binary.mjs"

const { IYW_NATIVE_CACHE_KEY: key, RUNNER_TEMP: temp } = process.env
const directory = key && temp && join(temp, "desktop-native")

function checksum(path, target) {
  if (!lstatSync(path).isFile()) throw Error("Expected a regular binary")
  const bytes = readFileSync(path)
  if (!target.endsWith("-windows-msvc")) verifyHelperBinary(bytes, target)
  return createHash("sha256").update(key).update(bytes).digest("hex")
}

export function nativeComponent({ name, target, path, build, verify }) {
  if (!directory) {
    build()
    verify?.()
    return
  }
  const cached = join(directory, name)
  if (existsSync(cached)) {
    try {
      if (readFileSync(cached + ".sha256", "utf8") !== checksum(cached, target))
        throw Error("Digest mismatch")
      mkdirSync(dirname(path), { recursive: true })
      copyFileSync(cached, path)
      chmodSync(path, 0o755)
      verify?.()
      console.log(`[native-component] reused ${name} for ${target}`)
      return
    } catch {
      console.warn(
        `::warning::Invalid ${name} cache for ${target}. Rebuilding.`
      )
    }
  }
  build()
  verify?.()
  try {
    const digest = checksum(path, target)
    mkdirSync(directory, { recursive: true })
    copyFileSync(path, cached)
    writeFileSync(cached + ".sha256", digest)
    console.log(`[native-component] compiled ${name} for ${target}`)
  } catch {
    console.warn(`::warning::Could not retain ${name} for ${target}.`)
  }
}
