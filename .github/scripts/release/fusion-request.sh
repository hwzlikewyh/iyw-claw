#!/usr/bin/env bash
set -euo pipefail

if [[ ! "${FUSION_RELEASE_TOKEN:-}" =~ ^[a-f0-9]{64}$ ]]; then
  echo "::error::Configure FUSION_RELEASE_TOKEN with 64 lowercase hex characters."
  exit 1
fi
if [[ ! "$FUSION_RELEASE_ID" =~ ^[1-9][0-9]*$ || ! "$FUSION_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.-]+)?$ ]]; then
  echo "::error::Expected a positive Fusion release ID and a version without v."
  exit 1
fi

readonly release_credential="$FUSION_RELEASE_TOKEN"
unset FUSION_RELEASE_TOKEN
readonly release_api="https://gateway.iyw.cn/iyw-fusion-api/release-ci/v1/app-releases"
readonly query="releaseId=$FUSION_RELEASE_ID&version=$FUSION_VERSION"
readonly detail_url="$release_api/detail?$query"

request() {
  printf 'X-IYW-Release-Token: %s\n' "$release_credential" |
    curl --fail --silent --show-error --max-time 60 --header @- "$@" |
    jq -ce '
      if .code == 1 then .
      elif .data.errorCode == "RELEASE_TOKEN_INVALID" then error("FUSION_RELEASE_TOKEN rejected by Fusion")
      elif (.code | tostring) == "403" then error("Gateway rejected release-ci/v1. Check the service authentication route")
      elif (.data.error.code? // "" | test("^[A-Z0-9_]{1,80}$")) then error("Fusion rejected request: " + .data.error.code)
      else error("Unexpected Fusion release response") end'
}

validate_release() {
  request "$detail_url" | jq -e --arg version "$FUSION_VERSION" --arg id "$FUSION_RELEASE_ID" '
    .data.release | .id == $id and .productKey == "iyw-claw" and .version == $version and
    .channel == "stable" and .updatePolicy == "optional" and .rolloutMode == "manual" and
    .rolloutBasisPoints == 100 and (.status == "draft" or .status == "published")' >/dev/null ||
    { echo "::error::Check the Fusion release ID, version, credential and manual 1% rollout." >&2; return 1; }
}
