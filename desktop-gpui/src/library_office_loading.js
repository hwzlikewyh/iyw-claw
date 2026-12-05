(() => {
  let frame = document.querySelector("iframe[data-office]")
  if (!frame) return
  const key = __PREVIEW_KEY__
  const channel = "iyw-office-document"
  const entry = frame.src
  const DEADLINE_MS = 20_000
  const MAX_RETRIES = 2
  let retries = 0
  let done = false
  let closed = false
  let timer
  const report = (status) => window.ipc?.postMessage(JSON.stringify({ key, status }))
  const deadline = () => {
    if (done) return
    if (retries < MAX_RETRIES) {
      retries++
      report("recovering")
      // 更换 iframe，晚到的旧窗口消息不能影响当前预览。
      const next = frame.cloneNode(false)
      frame.replaceWith(next)
      frame = next
      frame.src = entry
      timer = setTimeout(deadline, DEADLINE_MS)
    } else {
      report("error")
    }
  }
  addEventListener("message", (event) => {
    if (closed || done || event.source !== frame.contentWindow) return
    if (event.origin !== "https://view.officeapps.live.com") return
    const value = event.data
    if (value?.channel !== channel || value.key !== key || value.status !== "ready") return
    done = true
    clearTimeout(timer)
    report("ready")
  })
  const close = () => {
    closed = true
    done = true
    clearTimeout(timer)
    frame.src = "about:blank"
  }
  addEventListener("iyw-preview-close", close, { once: true })
  addEventListener("pagehide", close, { once: true })
  timer = setTimeout(deadline, DEADLINE_MS)
})()
