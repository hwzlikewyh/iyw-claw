(() => {
  if (location.protocol !== "https:" || !location.hostname.endsWith(".officeapps.live.com")) return
  const key = __PREVIEW_KEY__
  const channel = "iyw-office-document"
  let sent = false
  let timer
  const send = (status) => {
    if (sent) return
    sent = true
    clearInterval(timer)
    parent.postMessage({ channel, key, status }, "*")
  }
  const visible = (element) => {
    const rect = element.getBoundingClientRect()
    return rect.width >= 150 && rect.height >= 100 &&
      rect.bottom > 0 && rect.right > 0 &&
      rect.top < innerHeight && rect.left < innerWidth &&
      getComputedStyle(element).visibility !== "hidden"
  }
  const check = () => {
    // Word/PPT 页面为已解码的页面图或画布。外层 wacframe、加载图不代表正文就绪。
    const picture = [...document.images].some((image) =>
      image.complete && image.naturalWidth >= 150 && image.naturalHeight >= 100 && visible(image))
    const page = [...document.querySelectorAll(
      ".Page, .WACPage, .WACPageImage, .PageContainer, [data-page-number], [data-page-index]"
    )].some((element) => visible(element) && element.textContent.trim().length > 20)
    const canvas = [...document.querySelectorAll("canvas")].some((element) =>
      element.width >= 150 && element.height >= 100 && visible(element))
    if (picture || page || canvas) send("ready")
  }
  addEventListener("message", (event) => {
    const value = event.data
    if (!value || value.channel !== channel || value.key !== key || value.status !== "ready") return
    if (!/^https:\/\/[^/]+\.officeapps\.live\.com$/.test(event.origin)) return
    if (![...document.querySelectorAll("iframe")].some((frame) => frame.contentWindow === event.source)) return
    send("ready")
  })
  timer = setInterval(check, 500)
  addEventListener("pagehide", () => clearInterval(timer), { once: true })
  addEventListener("DOMContentLoaded", check, { once: true })
})()
