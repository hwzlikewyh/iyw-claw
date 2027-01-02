const $ = (selector) => document.querySelector(selector)
const NOTICE_MS = 3500
// 单页查询包含宿主确认、目录检查和网关等待，补采占用不能先于请求到期。
const READ_REQUEST_MS = 6 * 60_000
const SAVED = HOSTED ? "已保存" : "仅当前页面"
let noticeTimer

function notify(text) {
  const target = $("#notice")
  target.textContent = text
  target.hidden = false
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => { target.hidden = true }, NOTICE_MS)
}
