const slidePageCss = `
body[data-hcd-source-format="pptx"]{display:block!important;box-sizing:border-box;width:100%!important;max-width:none!important;min-width:0!important;margin:0!important;padding:16px!important;background:#eef1f5;box-shadow:none}
.office-slide-page{position:relative;margin:0 auto 16px;overflow:hidden;box-shadow:0 2px 10px #0002}
body[data-office-slide-size]>.hcd-lazy-placeholder[data-office-region="slide"]{width:min(100%,var(--office-slide-width));aspect-ratio:var(--office-slide-ratio);min-height:0!important;margin:0 auto 16px}
.office-slide-page>.hcd-slide{position:absolute!important;left:0;top:0;margin:0!important;transform-origin:top left}
.hcd-slide-text{flex-shrink:0}
@media print{body[data-hcd-source-format="pptx"]{padding:0!important}.office-slide-page{margin:0;box-shadow:none;break-after:page}.office-slide-page:last-child{break-after:auto}.office-slide-page>.hcd-slide{transform:none!important}}
`

function prepareSlide(node) {
  if (!node.matches(".hcd-slide")) return node
  const page = node.ownerDocument.createElement("section")
  page.className = "office-slide-page"
  page.append(node)
  // 字体需要在节点接入文档后再按实际字体解析。
  requestAnimationFrame(() => applyWindowsNotoFace(node))
  return page
}

function observeSlides(body) {
  const style = getComputedStyle(body)
  let available = body.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight)
  function fit(page) {
    const slide = page.firstElementChild
    const w = parseFloat(slide.style.width), h = parseFloat(slide.style.height)
    if (!(w > 0 && h > 0)) return
    if (!body.hasAttribute("data-office-slide-size")) {
      body.style.setProperty("--office-slide-width", w + "px")
      body.style.setProperty("--office-slide-ratio", w + " / " + h)
      body.dataset.officeSlideSize = ""
    }
    const scale = Math.min(1, Math.max(1, available) / w)
    page.style.width = w * scale + "px"
    page.style.height = h * scale + "px"
    slide.style.transform = "scale(" + scale + ")"
  }
  const observer = new ResizeObserver(([entry]) => {
    const width = entry.contentRect.width
    if (width === available) return
    available = width
    body.querySelectorAll(".office-slide-page").forEach(fit)
  })
  observer.observe(body)
  return { fit, disconnect: () => observer.disconnect() }
}

function standaloneSlides(body, head) {
  if (body.dataset.hcdSourceFormat !== "pptx") return
  const style = body.ownerDocument.createElement("style")
  style.textContent = slidePageCss
  head.append(style)
  const layout = observeSlides(body)
  for (const slide of [...body.querySelectorAll(":scope>.hcd-slide")]) {
    // 备注记录所属幻灯片，正文的 data-hcd-notes-part 仅指向备注。
    if (slide.matches('[data-hcd-notes-owner], [data-hcd-source-part*="/notesSlides/"]')) {
      slide.remove()
      continue
    }
    const marker = body.ownerDocument.createComment("slide")
    slide.before(marker)
    const page = prepareSlide(slide)
    marker.replaceWith(page)
    if (page.matches(".office-slide-page")) layout.fit(page)
  }
  const first = body.querySelector(".office-slide-page>.hcd-slide")
  if (first) {
    const w = first.style.width, h = first.style.height
    style.textContent += "@page{size:" + w + " " + h + ";margin:0}@media print{.office-slide-page{width:" + w + "!important;height:" + h + "!important}}"
  }
}
