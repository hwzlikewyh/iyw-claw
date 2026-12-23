const basisPointsPerPercent = 100

async function readOffers(api, platform, version) {
  const route = `/app-updates/v1/check/${platform}`
  const [offer, current] = await Promise.all([
    api(`${route}/0.1.92?reason=manual`),
    api(`${route}/${version}?reason=manual`),
  ])
  if (current && Object.keys(current).length > 0)
    throw Error(`Current version unexpectedly receives an update: ${platform}`)
  return [platform, offer]
}

// 稳定通道的向导由 Fusion 独立选版，安装载荷仍须来自此次桌面发布。
function verifyInstaller(update, catalog) {
  const guide = update.bootstrapper
  const selected = catalog.artifacts.filter(
    (a) =>
      a.target === "windows" &&
      a.arch === "x86_64" &&
      a.packageKind === "bootstrapper"
  )
  const item = selected[0]
  if (
    selected.length !== 1 ||
    !guide ||
    !item.signature ||
    guide.installer_version !== catalog.version ||
    guide.installer_release_id !== catalog.releaseId ||
    guide.artifact_id !== item.artifactId ||
    guide.signature !== item.signature ||
    guide.sha256 !== item.sha256 ||
    guide.size !== item.size
  )
    throw Error("Update offer does not match the stable Windows installer")
}

export async function verifyUpdateCatalog(api, release, inputs) {
  const platform = (item) => `${item.target}/${item.arch}`
  const platforms = [...new Set(inputs.map(platform))]
  const requests = platforms.map((key) => readOffers(api, key, release.version))
  const [entries, installer] = await Promise.all([
    Promise.all(requests),
    inputs.some((input) => input.packageKind === "bootstrapper")
      ? api("/app-updates/v1/latest?product=iyw-claw-installer&channel=stable")
      : null,
  ])
  const offers = new Map(entries)
  for (const input of inputs) {
    const key = platform(input)
    const update = offers.get(key)
    if (
      !update ||
      update.version !== release.version ||
      update.release_id !== release.id ||
      update.rollout_percent !==
        release.rolloutBasisPoints / basisPointsPerPercent
    )
      throw Error(`Published release update check failed: ${key}`)
    if (input.packageKind === "bootstrapper") {
      verifyInstaller(update, installer)
      continue
    }
    const payload = input.packageKind === "app_payload_zip"
    const file = payload ? update.app_payload : update
    if (
      file?.sha256 !== input.sha256 ||
      file?.size !== input.size ||
      (payload && file?.release_id !== release.id)
    )
      throw Error(`Published artifact mismatch: ${key}/${input.packageKind}`)
  }
}
