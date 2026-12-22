#!/usr/bin/env bash
set -euo pipefail

abort_release() {
  echo "::error::$1" >&2
  exit 1
}

validate_version() {
  local major minor patch
  if [[ ! "$version" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)(\.(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*)?$ ]]; then
    abort_release "Expected a semantic version without a leading v."
  fi
  IFS='.' read -r major minor patch <<< "${version%%-*}"
  if (( major == 0 && (minor < 1 || (minor == 1 && patch < 93)) )); then
    abort_release "Desktop releases require version 0.1.93 or newer."
  fi
}

check_existing_tag() {
  local draft
  draft="$(gh api --paginate "repos/$GITHUB_REPOSITORY/releases?per_page=100" --jq ".[] | select(.tag_name == \"$tag\") | .draft")"
  if [[ -n "$draft" && "$draft" != "true" ]]; then
    abort_release "Release $tag is published or ambiguous."
  fi
  source_ref="$(git rev-parse "$tag^{commit}")"
  git merge-base --is-ancestor "$source_ref" HEAD ||
    abort_release "Tag $tag is not based on $DEFAULT_BRANCH."
  git diff --quiet "$source_ref" HEAD -- . \
    ':(exclude).github/workflows' ':(exclude).github/scripts/release' \
    ':(exclude)scripts/release-desktop.mjs' ':(exclude)docs/release-desktop.md' \
    ':(exclude)src-tauri/scripts/finalize-staged-windows.mjs' ||
    abort_release "Application source changed since $tag. Use a new release version."
  echo "Reusing tag $tag at $source_ref."
}

validate_sources() {
  local cargo_version
  cargo_version="$(cargo metadata --manifest-path src-tauri/Cargo.toml --no-deps --format-version 1 |
    jq -er '.packages[] | select(.name == "iyw-claw") | .version')"
  [[ "$cargo_version" == "$version" ]] || abort_release "Cargo metadata version differs from $version."
  for file in package.json src-tauri/tauri.conf.json; do
    [[ "$(jq -er .version "$file")" == "$version" ]] || abort_release "$file version differs from $version."
  done
}

if [[ "$GITHUB_EVENT_NAME" == "workflow_dispatch" ]]; then
  version="$INPUT_VERSION"
else
  version="${GITHUB_REF_NAME#v}"
fi
validate_version
tag="v$version"
source_ref=""
if git show-ref --verify --quiet "refs/tags/$tag"; then
  check_existing_tag
elif [[ "$GITHUB_EVENT_NAME" == "workflow_dispatch" ]]; then
  [[ "$(git rev-parse "origin/$DEFAULT_BRANCH")" == "$GITHUB_SHA" ]] ||
    abort_release "$DEFAULT_BRANCH advanced while this release was queued. Dispatch it again."
  node scripts/set-version.mjs "$version"
  git add package.json src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/tauri.conf.json
else
  abort_release "Release tag $tag is missing."
fi
validate_sources
tree="$(git write-tree)"
if [[ -n "$source_ref" ]]; then tree="$(git rev-parse "$source_ref^{tree}")"; fi
printf 'version=%s\nrelease_tag=%s\nsource_ref=%s\ntree=%s\n' "$version" "$tag" "$source_ref" "$tree" >> "$GITHUB_OUTPUT"
