#!/usr/bin/env bash
# 下载安装器仓库已发布的 macOS / Linux 安装向导，并登记为环境事务入口。
# 运行环境事务已并入向导：随包向导、首次启动修复与后续更新都用同一份产物，
# 因此这里必须取到带 environment 能力的正式发布，否则应用包无法出包。
set -euo pipefail

tag="${1:-${IYW_CLAW_INSTALLER_TAG:-v0.2.32}}"
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Invalid installer release tag: $tag" >&2; exit 1; }
: "${GH_TOKEN:?INSTALLER_REPO_TOKEN is required}"
command -v gh >/dev/null || { echo "::error::gh is required to download the published installer release"; exit 1; }
# GH_FORCE_TTY 即使设为 0 也会开启终端输出，颜色转义会破坏 JSON。
unset GH_FORCE_TTY CLICOLOR_FORCE FORCE_COLOR
export NO_COLOR=1 CLICOLOR=0 TERM=dumb
repo=hwzlikewyh/iyw-claw-installer

normalize_arch() {
  case "$1" in
    x86_64 | amd64) echo x86_64 ;;
    aarch64 | arm64) echo aarch64 ;;
    *) return 1 ;;
  esac
}

host_arch="$(normalize_arch "$(uname -m)")" || { echo "::error::Unsupported architecture: $(uname -m)"; exit 1; }
# 交叉编译时按目标三元组取包；未指定时按本机架构。
target_arch="$host_arch"
if [[ -n "${WIZARD_TARGET:-}" ]]; then
  target_arch="$(normalize_arch "${WIZARD_TARGET%%-*}")" || { echo "::error::Unsupported target architecture: $WIZARD_TARGET"; exit 1; }
fi

case "$(uname -s)" in
  Darwin) asset="YuanAssistant-Setup-macos-universal.zip" ;;
  Linux) asset="YuanAssistant-Setup-linux-$target_arch.tar.gz" ;;
  *) echo "::error::prepare-environment-wizard.sh supports macOS and Linux"; exit 1 ;;
esac

release="$(gh release view "$tag" --repo "$repo" --json isDraft,isPrerelease,assets)"
# 发布状态与摘要由 GitHub 提供；摘要必须与下载结果一致，签名复核在暂存与打包阶段完成。
expected="$(node -e '
const [release, name] = process.argv.slice(1)
const parsed = JSON.parse(require("node:util").stripVTControlCharacters(release))
if (parsed.isDraft || parsed.isPrerelease) { console.error("A published stable installer release is required"); process.exit(1) }
const assets = parsed.assets.filter((item) => item.name === name)
if (assets.length !== 1 || !/^sha256:[a-f0-9]{64}$/.test(assets[0].digest ?? "")) { console.error("Installer artifact digest is missing"); process.exit(1) }
process.stdout.write(assets[0].digest.slice(7))
' "$release" "$asset")"

directory="$RUNNER_TEMP/environment-wizard-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
mkdir -p "$directory"
gh release download "$tag" --repo "$repo" --pattern "$asset" --dir "$directory"
file="$directory/$asset"
actual="$(node -e '
const [path] = process.argv.slice(1)
process.stdout.write(require("node:crypto").createHash("sha256").update(require("node:fs").readFileSync(path)).digest("hex"))
' "$file")"
[[ "$actual" == "$expected" ]] || { echo "::error::Installer digest mismatch"; exit 1; }

destination="$directory/extracted"
mkdir -p "$destination"
if [[ "$(uname -s)" == Darwin ]]; then
  ditto -x -k "$file" "$destination"
  # __MACOSX 里只有 AppleDouble 元数据文件，不能当作向导可执行文件。
  wizard="$(find "$destination" -name __MACOSX -prune -o -type f -path '*.app/Contents/MacOS/*' -print -quit)"
else
  tar -xzf "$file" -C "$destination"
  wizard="$(find "$destination" -type f -name yuan-assistant-installer -print -quit)"
fi
if [[ -z "$wizard" || ! -f "$wizard" ]]; then
  echo "::error::installer wizard executable was not found"
  exit 1
fi
chmod +x "$wizard"

if [[ "$(uname -s)" == Darwin ]]; then
  bundle="$(dirname "$(dirname "$(dirname "$wizard")")")"
  codesign --verify --deep --strict "$bundle"
  codesign -d --verbose=4 "$bundle" 2>&1 | grep -E '^(Authority|Timestamp)=' || true
fi

# 向导是图形程序：Linux 下没有显示环境时用 xvfb 运行能力查询。
# 交叉编译时无法在本机执行目标架构的向导，能力由发布标签与同版本的其他架构产物保证。
if [[ "$(uname -s)" == Linux && "$target_arch" != "$host_arch" ]]; then
  echo "capability probe skipped: cross-compiling for $target_arch on $host_arch"
else
  probe=("$wizard" --capabilities)
  if [[ "$(uname -s)" == Linux && -z "${DISPLAY:-}" && -z "${WAYLAND_DISPLAY:-}" ]]; then
    command -v xvfb-run >/dev/null || { echo "::error::xvfb-run is required to probe the install wizard"; exit 1; }
    probe=(xvfb-run -a "${probe[@]}")
  fi
  output="$("${probe[@]}")"
  node -e '
const [output, tag] = process.argv.slice(1)
const line = output.split(/\r?\n/).filter((value) => value.trim().startsWith("{")).pop()
const capabilities = line ? JSON.parse(line) : null
if (!capabilities || capabilities.environment !== 1) {
  console.error(`Installer release ${tag} predates wizard-owned environment transactions; publish a newer installer release and set IYW_CLAW_INSTALLER_TAG`)
  process.exit(1)
}
process.stdout.write(`${capabilities.target}/${capabilities.arch}`)
' "$output" "$tag"
  echo
fi

if [[ -n "${GITHUB_ENV:-}" ]]; then
  {
    echo "IYW_CLAW_INSTALLER_PATH=$wizard"
    # 暂存与打包后的校验据此要求随包向导必须存在。
    echo "IYW_CLAW_REQUIRE_BUNDLED_WIZARD=1"
  } >> "$GITHUB_ENV"
fi
echo "environment wizard: $wizard"
