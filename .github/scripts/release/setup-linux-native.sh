#!/usr/bin/env bash
set -euo pipefail

target="${1:?Expected a native Linux target}"
sudo apt-get -o Dir::Etc::sourceparts=- update
sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev \
  librsvg2-dev libssl-dev patchelf xdg-utils desktop-file-utils

if [[ "$target" == "aarch64-unknown-linux-gnu" ]]; then
  gcc -dumpmachine
  sudo apt-get install -y lld
  linker="$RUNNER_TEMP/iyw-arm64-linker"
  printf '%s\n' '#!/bin/sh' 'exec /usr/bin/gcc -fuse-ld=lld "$@"' > "$linker"
  chmod +x "$linker"
  {
    echo "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$linker"
    echo "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_AR=ar"
  } >> "$GITHUB_ENV"
fi
