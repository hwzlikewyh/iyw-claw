#!/usr/bin/env bash
# 在目标平台上打包同一套 GPUI、维护程序和已导出的网页资源。
set -euo pipefail

target="${1:?usage: package-unix.sh <native Rust target>}"
cd "$(dirname "$0")/.."
version=$(node -p "require('./package.json').version")
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ "$(rustc -vV | sed -n 's/^host: //p')" = "$target" ]]
case "$target" in
  x86_64-unknown-linux-gnu) arch=amd64 ;;
  aarch64-unknown-linux-gnu) arch=arm64 ;;
  x86_64-apple-darwin) arch=x86_64 ;;
  aarch64-apple-darwin) arch=arm64 ;;
  *) echo "Unsupported GPUI target $target" >&2; exit 1 ;;
esac

destination="$PWD/desktop-gpui/target/packages/$target"
stage=$(mktemp -d "${TMPDIR:-/tmp}/iyw-gpui.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$destination"
desktop="$PWD/desktop-gpui/target/release/iyw-gpui-desktop"
helper="$PWD/desktop-gpui/target/release/iyw-computer-helper"
environment="$PWD/src-tauri/binaries/iyw-environment-$target"

copy_runtime() {
  local bin="$1" resources="$2" helper_dir="$3"
  mkdir -p "$bin" "$resources" "$helper_dir"
  install -m 755 "$desktop" "$bin/iyw-gpui-desktop"
  install -m 755 "$environment" "$bin/iyw-environment"
  install -m 755 "$helper" "$helper_dir/iyw-computer-helper"
  cp -R out "$resources/out"
  install -m 644 LICENSE THIRD_PARTY_NOTICES.md "$resources/"
}

verify_runtime() {
  local bin="$1" resources="$2" helper_dir="$3"
  test ! -e "$bin/iyw-claw-server"
  for page in index.html workspace.html workspace/panel.html native-market.html; do
    test -s "$resources/out/$page"
  done
  node --input-type=module - "$bin" "$helper_dir" "$target" "$version" <<'JS'
import { execFileSync } from "node:child_process"
import { join } from "node:path"
import { verifyEnvironmentHelper, verifyEnvironmentRuntime } from "./src-tauri/scripts/environment-helper-runtime.mjs"
const [bin, helperDir, target, version] = process.argv.slice(2)
const host = join(bin, "iyw-gpui-desktop")
const helper = join(helperDir, "iyw-computer-helper")
const read = (file, arg) => execFileSync(file, [arg], {encoding:"utf8", timeout:20000}).trim()
if (read(host, "--version") !== version) throw new Error("GPUI runtime version mismatch")
const identity = JSON.parse(read(helper, "--identity"))
if (identity.target !== target || identity.version !== version || !identity.source)
  throw new Error("GPUI computer helper mismatch")
const embedded = JSON.parse(read(host, "--internal-xinghe-runtime-info"))
if (embedded.mode !== "in-process" || embedded.helpers !== "same-executable")
  throw new Error("Embedded runtime is missing")
verifyEnvironmentRuntime(host, target)
verifyEnvironmentRuntime(helper, target)
verifyEnvironmentHelper(join(bin, "iyw-environment"), target, version)
JS
}

package_linux() {
  local root="$stage/package" dir=opt/iyw-claw-gpui
  local contents="$root/$dir" icon=usr/share/icons/hicolor/256x256/apps
  local applications=usr/share/applications
  copy_runtime "$contents" "$contents" "$contents"
  mkdir -p "$root/DEBIAN" "$root/$applications" "$root/$icon"
  install -m 644 src-tauri/icons/128x128@2x.png "$root/$icon/iyw-gpui-desktop.png"
  cat > "$root/$applications/iyw-gpui-desktop.desktop" <<'DESKTOP'
[Desktop Entry]
Version=1.0
Name=原助理 GPUI
Type=Application
Exec=/opt/iyw-claw-gpui/iyw-gpui-desktop
Icon=iyw-gpui-desktop
Categories=Development;Utility;
Terminal=false
StartupNotify=true
DESKTOP
  desktop-file-validate "$root/$applications/iyw-gpui-desktop.desktop"
  mkdir -p "$stage/debian"
  cat > "$stage/debian/control" <<'DEBIAN'
Source: iyw-claw-gpui
Section: devel
Priority: optional
Maintainer: iyw-claw

Package: iyw-claw-gpui
Architecture: any
Description: 原助理 GPUI 原生工作台
DEBIAN
  local depends
  depends=$(cd "$stage" && dpkg-shlibdeps -O -e"$contents/iyw-gpui-desktop" \
    -e"$contents/iyw-computer-helper" -e"$contents/iyw-environment")
  [[ "$depends" == shlibs:Depends=* ]]
  cat > "$root/DEBIAN/control" <<EOF
Package: iyw-claw-gpui
Version: $version
Architecture: $arch
Maintainer: iyw-claw
Section: devel
Priority: optional
Depends: ${depends#shlibs:Depends=}, libvulkan1, xdg-utils
Description: 原助理 GPUI 原生工作台
EOF
  artifact="$destination/iyw-claw-gpui_${version}_${arch}.deb"
  dpkg-deb --root-owner-group --build "$root" "$artifact"
  test "$(dpkg-deb --field "$artifact" Architecture)" = "$arch"
  test "$(dpkg-deb --field "$artifact" Version)" = "$version"
  test "$(dpkg-deb --field "$artifact" Package)" = iyw-claw-gpui
  dpkg-deb --extract "$artifact" "$stage/verify"
  local release="$stage/verify/$dir"
  verify_runtime "$release" "$release" "$release"
  if [[ -n "${GITHUB_ACTIONS:-}" ]]; then
    verify_linux_window "$release/iyw-gpui-desktop"
  fi
}

verify_linux_window() {
  local sandbox="$stage/window"
  mkdir -p "$sandbox"
  HOME="$sandbox" XDG_DATA_HOME="$sandbox/data" XDG_CONFIG_HOME="$sandbox/config" \
    XDG_CACHE_HOME="$sandbox/cache" IYW_CLAW_COMPUTER_USE=0 \
    xvfb-run -a -s "-screen 0 1440x960x24" bash -euo pipefail -s -- "$1" <<'SMOKE'
"$1" --workspace > "$HOME/first-launch.log" 2>&1 &
host=$!
cleanup() {
  if [[ $? != 0 ]]; then tail -n 40 "$HOME/first-launch.log" >&2; fi
  kill -TERM "$host" 2>/dev/null || true
  wait "$host" 2>/dev/null || true
}
trap cleanup EXIT
for _ in {1..90}; do
  kill -0 "$host"
  if xwininfo -root -tree | grep -F '原生工作台' >/dev/null; then
    timeout 15s "$1" --workspace
    kill -0 "$host"
    exit 0
  fi
  sleep 1
done
echo "GPUI window was not visible on the virtual X11 display" >&2
exit 1
SMOKE
}

app_info() {
  local contents="$1" executable="$2" identifier="$3"
  cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIdentifier</key><string>$identifier</string>
  <key>CFBundleExecutable</key><string>$executable</string>
  <key>CFBundleName</key><string>$executable</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
  plutil -lint "$contents/Info.plist"
}

package_mac() {
  local disk="$stage/disk" identity="${APPLE_SIGNING_IDENTITY:--}"
  local app="$disk/原助理 GPUI.app"
  local contents="$app/Contents" helper_app="$app/Contents/Helpers/iyw-computer-helper.app"
  local helpers="$helper_app/Contents/MacOS"
  copy_runtime "$contents/MacOS" "$contents/Resources" "$helpers"
  app_info "$contents" iyw-gpui-desktop app.iywclaw
  app_info "$helper_app/Contents" iyw-computer-helper app.iywclaw.computer-helper
  plutil -insert CFBundleDisplayName -string '原助理 GPUI' "$contents/Info.plist"
  plutil -insert CFBundleIconFile -string 'icon.icns' "$contents/Info.plist"
  plutil -insert LSUIElement -bool YES "$helper_app/Contents/Info.plist"
  install -m 644 src-tauri/icons/icon.icns "$contents/Resources/icon.icns"
  local sign_args=(--force --sign "$identity")
  if [[ "$identity" != "-" ]]; then sign_args+=(--timestamp --options runtime); fi
  codesign "${sign_args[@]}" "$helper_app"
  codesign "${sign_args[@]}" "$contents/MacOS/iyw-environment"
  codesign "${sign_args[@]}" "$app"
  codesign --verify --deep --strict "$app"
  codesign -dv --verbose=4 "$app" 2>&1 | grep -Fx 'Identifier=app.iywclaw' >/dev/null
  codesign -dv --verbose=4 "$helper_app" 2>&1 | grep -Fx 'Identifier=app.iywclaw.computer-helper' >/dev/null
  verify_runtime "$contents/MacOS" "$contents/Resources" "$helpers"
  ln -s /Applications "$disk/Applications"
  artifact="$destination/iyw-claw-gpui_${version}_${arch}.dmg"
  hdiutil create -volname '原助理 GPUI' -srcfolder "$disk" -format UDZO -ov "$artifact"
  hdiutil verify "$artifact"
}

case "$target" in
  *-apple-darwin) package_mac ;;
  *-unknown-linux-gnu) package_linux ;;
esac
test -s "$artifact"
(cd "$destination" && shasum -a 256 "$(basename "$artifact")" > "$(basename "$artifact").sha256")
