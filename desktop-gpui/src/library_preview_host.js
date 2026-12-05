(() => {
  const key = __PREVIEW_KEY__
  const media = document.querySelector("video,audio")
  const frame = document.querySelector("iframe")
  const report = (status) => {
    window.ipc?.postMessage(JSON.stringify({ key, status }))
  }
  const apply = () => {
    const settings = window.__iywPreviewSettings || { zoom: 1, rate: 1 }
    if (media) {
      media.playbackRate = settings.rate
      const content = document.getElementById("content")
      content.style.width = settings.zoom * 100 + "%"
      content.style.height = settings.zoom * 100 + "%"
    }
  }
  window.addEventListener("iyw-preview-settings", apply)
  if (media) {
    media.addEventListener("loadedmetadata", () => { apply(); report("ready") })
    media.addEventListener("error", () => report("error"))
    if (media.readyState >= 1) { apply(); report("ready") }
    document.getElementById("viewport").style.background = media.tagName === "VIDEO" ? "black" : "#f7f7f7"
  }
  if (frame) {
    frame.addEventListener("load", () => { if (!frame.hasAttribute("data-office")) report("ready") })
    frame.addEventListener("error", () => { if (!frame.hasAttribute("data-office")) report("error") })
  }
  const release = () => {
    if (media) {
      media.pause()
      media.removeAttribute("src")
      media.load()
    }
    if (frame) frame.src = "about:blank"
  }
  window.addEventListener("iyw-preview-close", release, { once: true })
  window.addEventListener("pagehide", release, { once: true })
  apply()
})()
