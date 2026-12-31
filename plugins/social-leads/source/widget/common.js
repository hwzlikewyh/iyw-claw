const $ = (selector) => document.querySelector(selector)
const NOTICE_MS = 3500
const SAVED = HOSTED ? "已保存" : "仅当前页面"
let noticeTimer

function notify(text) {
  const target = $("#notice")
  target.textContent = text
  target.hidden = false
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => { target.hidden = true }, NOTICE_MS)
}
