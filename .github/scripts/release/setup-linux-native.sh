#!/usr/bin/env bash
set -euo pipefail

target="${1:?Expected a native Linux target}"
packages=(libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
  libssl-dev patchelf xdg-utils desktop-file-utils
  xvfb xauth libarchive13 libsodium23)
if [[ "$target" == aarch64-unknown-linux-gnu ]]; then packages+=(lld); fi

readonly index_timeout=90s download_timeout=150s kill_grace=10s
readonly network_timeout=20
readonly sources=/etc/apt/sources.list
apt_options=(-o Dir::Etc::sourceparts=- -o Acquire::Retries=1
  -o "Acquire::http::Timeout=$network_timeout" -o "Acquire::https::Timeout=$network_timeout")

# 限时只作用于下载，不能中断 dpkg。下载的包由 APT 按签名索引校验。
fetch_packages() {
  sudo timeout -k "$kill_grace" "$index_timeout" apt-get "${apt_options[@]}" \
    -o APT::Update::Error-Mode=any update || return $?
  sudo timeout -k "$kill_grace" "$download_timeout" apt-get "${apt_options[@]}" \
    -y --download-only install "${packages[@]}"
}

if ! fetch_packages; then
  # 只替换 Ubuntu 托管 x64 镜像域名，保留原发行版、组件和签名配置。
  if [[ "$target" == x86_64-unknown-linux-gnu ]] &&
    grep -qE 'https?://azure\.archive\.ubuntu\.com/ubuntu' "$sources"; then
    fallback=$(mktemp --suffix=.list)
    trap 'rm -f -- "$fallback"' EXIT
    sed -E 's@https?://azure\.archive\.ubuntu\.com/ubuntu@https://archive.ubuntu.com/ubuntu@g' \
      "$sources" > "$fallback"
    apt_options+=(-o "Dir::Etc::sourcelist=$fallback")
    echo "::warning::Ubuntu download failed or timed out, retrying via archive.ubuntu.com"
  else
    echo "::warning::Ubuntu download failed or timed out, retrying the configured mirror"
  fi
  fetch_packages
fi
sudo apt-get "${apt_options[@]}" -y --no-download install "${packages[@]}"

if [[ "$target" == "aarch64-unknown-linux-gnu" ]]; then
  gcc -dumpmachine
  linker="$RUNNER_TEMP/iyw-arm64-linker"
  printf '%s\n' '#!/bin/sh' 'exec /usr/bin/gcc -fuse-ld=lld "$@"' > "$linker"
  chmod +x "$linker"
  {
    echo "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$linker"
    echo "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_AR=ar"
  } >> "$GITHUB_ENV"
fi
