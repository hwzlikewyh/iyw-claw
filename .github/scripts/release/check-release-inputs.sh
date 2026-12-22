#!/usr/bin/env bash
set -euo pipefail

missing=()
for name in FUSION_RELEASE_TOKEN TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD IYW_CLAW_SAFENET_PIN; do
  if [[ "${!name:-}" != true ]]; then missing+=("$name"); fi
done
if [[ -z "${GH_TOKEN:-}" ]]; then missing+=(INSTALLER_REPO_TOKEN); fi
if [[ ! "${WINDOWS_SIGN_THUMBPRINT//[[:space:]:]/}" =~ ^[a-fA-F0-9]{40}$ ]]; then
  missing+=(WINDOWS_SIGN_THUMBPRINT)
fi
if [[ "$WIN7_ENABLED" == true && "$WIN7_CONFIGURED" != true ]]; then
  missing+=("Win7 WebView2 URLs and SHA-256 digests")
fi
if (( ${#missing[@]} )); then
  echo "::error::Missing or invalid release settings: ${missing[*]}"
  exit 1
fi

gh release view v0.2.11 --repo hwzlikewyh/iyw-claw-installer --json isDraft,isPrerelease,assets |
  jq -e '(.isDraft == false and .isPrerelease == false) and
    ([.assets[] | select(.name == "YuanAssistant-Setup-windows.exe" and .state == "uploaded" and
     .size > 0 and (.digest | test("^sha256:[a-f0-9]{64}$")))] | length == 1)' >/dev/null ||
  { echo "::error::Check INSTALLER_REPO_TOKEN and the published v0.2.11 Windows installer."; exit 1; }
