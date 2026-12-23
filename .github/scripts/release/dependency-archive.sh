#!/usr/bin/env bash
set -euo pipefail

target="${BUILD_TARGET:?}"
name="${EXPECTED_CACHE:?}"
[[ "$target" =~ ^[a-z0-9_-]+$ && "$name" =~ ^desktop-deps-v2-${target}-[a-f0-9]{64}-[a-f0-9]{64}$ ]]
root="src-tauri/target"
cache="$RUNNER_TEMP/desktop-deps"
archive="$cache/components.tar.zst"
reserve_kib=$(( 12 * 1024 * 1024 ))
tar_tool=tar
if [[ "$RUNNER_OS" == macOS ]]; then tar_tool=gtar; fi
if [[ "$RUNNER_OS" == Windows ]]; then
  if [[ -x /usr/bin/tar.exe ]]; then tar_tool=/usr/bin/tar.exe; fi
  cache="$(cygpath -u "$cache")"
  archive="$cache/components.tar.zst"
fi
checksum() {
  if command -v sha256sum >/dev/null; then
    sha256sum < "$archive"
  else
    shasum -a 256 < "$archive"
  fi
}

check_free_space() {
  local available
  available=$(df -Pk "$(dirname "$cache")" | awk 'NR==2 {print $4}')
  if (( available < reserve_kib )); then
    echo "::warning::Insufficient free space for the Rust dependency archive."
    return 1
  fi
}

save_dependencies() {
  check_free_space
  mkdir -p "$cache"
  cp "$(dirname "$cache")/desktop-sources.json" "$cache/sources.json"
  # macOS 的系统 Bash 会把 local 声明中的两组大括号展开合并成一个参数。
  local entries
  entries=(
    release/.fingerprint release/build release/deps
    "$target/release/.fingerprint" "$target/release/build" "$target/release/deps"
  )
  if [[ -d "$root/$target/release/gn_out" ]]; then
    entries+=("$target/release/gn_out")
  fi
  "$tar_tool" -C "$root" --exclude='*/iyw-claw-*' --exclude='*/iyw_claw-*' \
    --exclude='*/iyw_claw_lib-*' --exclude='*/libiyw_claw_lib-*' \
    -cf - "${entries[@]}" | zstd -q -T2 -1 -c > "$archive"
  checksum > "$cache/checksum"
  echo "$name" > "$cache/identity"
  echo "[desktop-deps] saved $name ($(du -h "$archive" | cut -f1))"
}

restore_dependencies() {
  [[ "$(cat "$cache/identity")" == "$RESTORED_CACHE" && "$(checksum)" == "$(cat "$cache/checksum")" ]]
  node --input-type=module <<'NODE'
import { join } from "node:path"
import { exclusions } from "./.github/scripts/release/component-sources.mjs"
const { RUNNER_TEMP, EXPECTED_CACHE, RESTORED_CACHE } = process.env
exclusions(join(RUNNER_TEMP, "desktop-deps"), EXPECTED_CACHE, RESTORED_CACHE)
NODE
  check_free_space
  local staging
  staging="$(mktemp -d "$(dirname "$cache")/desktop-restore.XXXXXX")"
  zstd -q -dc "$archive" | "$tar_tool" -C "$staging" -X "$cache/exclude" -xf -
  for profile in release "$target/release"; do
    [[ -d "$staging/$profile/.fingerprint" && -d "$staging/$profile/deps" && -d "$staging/$profile/build" ]]
    [[ ! -e "$root/$profile" ]]
  done
  mkdir -p "$root/$target"
  mv "$staging/release" "$root/release"
  mv "$staging/$target/release" "$root/$target/release"
  rmdir "$staging/$target" "$staging"
  echo "hit=true" >> "$GITHUB_OUTPUT"
  rm -f -- "$archive" "$cache/exclude"
  echo "[desktop-deps] restored $name"
}

case "${1:-}" in
  save) save_dependencies ;;
  restore) restore_dependencies ;;
  *) exit 2 ;;
esac
