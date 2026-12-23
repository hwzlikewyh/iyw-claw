"use client"

import type { AnnouncementItem } from "@/lib/types"

const ALLOWED_TAGS = new Set([
  "a",
  "b",
  "strong",
  "i",
  "em",
  "u",
  "s",
  "del",
  "p",
  "br",
  "hr",
  "h1",
  "h2",
  "h3",
  "h4",
  "ul",
  "ol",
  "li",
  "blockquote",
  "pre",
  "code",
  "span",
  "div",
  "img",
  "table",
  "thead",
  "tbody",
  "tr",
  "td",
  "th",
])

const ALLOWED_ATTRS: Record<string, Set<string>> = {
  a: new Set(["href", "title", "target", "rel"]),
  img: new Set(["src", "alt", "title", "width", "height"]),
  td: new Set(["colspan", "rowspan"]),
  th: new Set(["colspan", "rowspan"]),
  "*": new Set(["class", "style"]),
}

function sanitizeHtml(html: string): string {
  if (typeof window === "undefined" || typeof DOMParser === "undefined") {
    return ""
  }
  const doc = new DOMParser().parseFromString(html, "text/html")
  const out = document.createElement("div")

  const cleanChildren = (from: Node, to: Node) => {
    for (const child of Array.from(from.childNodes)) {
      if (child.nodeType === Node.TEXT_NODE) {
        to.appendChild(child.cloneNode(true))
        continue
      }
      if (child.nodeType !== Node.ELEMENT_NODE) continue
      const el = child as Element
      const tag = el.tagName.toLowerCase()
      if (!ALLOWED_TAGS.has(tag)) {
        // 不允许的标签：保留其清理后的子内容
        cleanChildren(el, to)
        continue
      }
      const clone = document.createElement(tag)
      const allowed = new Set([
        ...(ALLOWED_ATTRS[tag] ?? []),
        ...(ALLOWED_ATTRS["*"] ?? []),
      ])
      for (const attr of Array.from(el.attributes)) {
        const name = attr.name.toLowerCase()
        if (!allowed.has(name)) continue
        if (name === "href" || name === "src") {
          const v = attr.value.trim().toLowerCase()
          if (v.startsWith("javascript:") || v.startsWith("data:")) continue
        }
        if (
          name === "style" &&
          /expression\s*\(|url\s*\(\s*['"]?\s*javascript:/i.test(attr.value)
        ) {
          continue
        }
        clone.setAttribute(attr.name, attr.value)
      }
      if (tag === "a") {
        clone.setAttribute("target", "_blank")
        clone.setAttribute("rel", "noopener noreferrer")
      }
      cleanChildren(el, clone)
      to.appendChild(clone)
    }
  }

  cleanChildren(doc.body, out)
  return out.innerHTML
}

export function AnnouncementContent({ item }: { item: AnnouncementItem }) {
  if (item.contentFormat === "html") {
    const safe = sanitizeHtml(item.content)
    if (!safe) return null
    return (
      <div
        className="announcement-content text-sm leading-6 text-muted-foreground [&_a]:text-primary [&_a]:underline [&_h1]:mb-2 [&_h1]:text-base [&_h1]:font-semibold [&_h2]:mb-2 [&_h2]:text-sm [&_h2]:font-semibold [&_h3]:mb-1 [&_h3]:text-sm [&_h3]:font-semibold [&_img]:max-w-full [&_li]:my-0.5 [&_ol]:list-decimal [&_ol]:pl-5 [&_p]:my-2 [&_pre]:overflow-x-auto [&_pre]:rounded-md [&_pre]:bg-muted [&_pre]:p-2 [&_ul]:list-disc [&_ul]:pl-5"
        dangerouslySetInnerHTML={{ __html: safe }}
      />
    )
  }
  return (
    <p className="whitespace-pre-wrap text-sm leading-6 text-muted-foreground">
      {item.content}
    </p>
  )
}
