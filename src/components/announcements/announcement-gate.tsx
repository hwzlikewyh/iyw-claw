"use client"

import { useCallback, useEffect, useRef, useState } from "react"
import { Info, TriangleAlert } from "lucide-react"
import { useTranslations } from "next-intl"

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogMedia,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { ScrollArea } from "@/components/ui/scroll-area"
import { useIywAccount } from "@/contexts/iyw-account-context"
import {
  dismissAnnouncementToday,
  getAnnouncementState,
  listAnnouncements,
  markAnnouncementsRead,
} from "@/lib/api"
import type { AnnouncementItem, AnnouncementState } from "@/lib/types"
import { cn } from "@/lib/utils"

const POLL_INTERVAL_MS = 10 * 60 * 1000
const MAX_VISIBLE = 3

function todayKey(): string {
  const d = new Date()
  const y = d.getFullYear()
  const m = String(d.getMonth() + 1).padStart(2, "0")
  const day = String(d.getDate()).padStart(2, "0")
  return `${y}-${m}-${day}`
}

function isPending(
  item: AnnouncementItem,
  state: AnnouncementState,
  now: number
): boolean {
  if (state.read[item.id]) return false
  if (state.dismissed[item.id] === todayKey()) return false
  const publishAt = Date.parse(item.publishAt)
  if (Number.isFinite(publishAt) && publishAt > now) return false
  if (item.expireAt) {
    const expireAt = Date.parse(item.expireAt)
    if (Number.isFinite(expireAt) && expireAt <= now) return false
  }
  return true
}

const LEVEL_ICON: Record<string, typeof Info> = {
  info: Info,
  success: Info,
  warning: TriangleAlert,
  error: TriangleAlert,
}

const LEVEL_CLASS: Record<string, string> = {
  warning: "text-amber-600 dark:text-amber-400",
  error: "text-destructive",
}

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

function AnnouncementContent({ item }: { item: AnnouncementItem }) {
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

export function AnnouncementGate() {
  const t = useTranslations("Announcement")
  const { status } = useIywAccount()
  const [items, setItems] = useState<AnnouncementItem[]>([])
  const [index, setIndex] = useState(0)
  const wasAuthedRef = useRef(false)
  // 按钮已处理本次关闭时置位，避免 AlertDialog 的 onOpenChange 重复标记已读
  const actionHandledRef = useRef(false)

  const refresh = useCallback(async () => {
    try {
      const [list, st] = await Promise.all([
        listAnnouncements(),
        getAnnouncementState(),
      ])
      const now = Date.now()
      // 服务端已按 sort_order/publish_at 排好序，这里只过滤不重排
      const pending = (Array.isArray(list) ? list : [])
        .filter((item) => isPending(item, st, now))
        .slice(0, MAX_VISIBLE)
      setItems(pending)
      setIndex((prev) => Math.min(prev, Math.max(0, pending.length - 1)))
    } catch {
      // 静默失败：公告拉取失败不影响主流程
    }
  }, [])

  useEffect(() => {
    if (status !== "authenticated") {
      // 退出登录后清空，避免下次登录前残留弹窗；通过 ref 避免在 effect 里同步 setState
      if (wasAuthedRef.current) {
        wasAuthedRef.current = false
        queueMicrotask(() => {
          setItems([])
          setIndex(0)
        })
      }
      return
    }
    wasAuthedRef.current = true
    /* eslint-disable react-hooks/set-state-in-effect -- 登录后拉取公告属于外部数据同步 */
    void refresh()
    /* eslint-enable react-hooks/set-state-in-effect */
    const timer = window.setInterval(() => void refresh(), POLL_INTERVAL_MS)
    return () => window.clearInterval(timer)
  }, [status, refresh])

  const current = items[index] ?? null
  const open = current !== null

  const closeCurrent = useCallback(async () => {
    if (!current) return
    const id = current.id
    actionHandledRef.current = true
    const next = items.filter((it) => it.id !== id)
    setItems(next)
    setIndex((i) => Math.min(i, Math.max(0, next.length - 1)))
    try {
      await markAnnouncementsRead([id])
    } catch {
      // 忽略
    }
    void refresh()
  }, [current, items, refresh])

  const dismissToday = useCallback(async () => {
    if (!current) return
    const id = current.id
    actionHandledRef.current = true
    const next = items.filter((it) => it.id !== id)
    setItems(next)
    setIndex((i) => Math.min(i, Math.max(0, next.length - 1)))
    try {
      await dismissAnnouncementToday(id)
    } catch {
      // 忽略
    }
    void refresh()
  }, [current, items, refresh])

  const Icon = current ? (LEVEL_ICON[current.level] ?? Info) : Info
  const mediaClass = current ? LEVEL_CLASS[current.level] : undefined

  return (
    <AlertDialog
      open={open}
      onOpenChange={(o) => {
        if (o) return
        if (actionHandledRef.current) {
          actionHandledRef.current = false
          return
        }
        // ESC / 点击遮罩关闭视为"知道了"
        void closeCurrent()
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogMedia className={cn(mediaClass)}>
            <Icon />
          </AlertDialogMedia>
          <AlertDialogTitle>{current?.title ?? ""}</AlertDialogTitle>
          {current?.summary ? (
            <AlertDialogDescription>{current.summary}</AlertDialogDescription>
          ) : null}
        </AlertDialogHeader>
        {current ? (
          <ScrollArea className="max-h-72">
            <AnnouncementContent item={current} />
          </ScrollArea>
        ) : null}
        <AlertDialogFooter>
          <AlertDialogCancel onClick={() => void dismissToday()}>
            {t("dismissToday")}
          </AlertDialogCancel>
          <AlertDialogAction onClick={() => void closeCurrent()}>
            {t("gotIt")}
          </AlertDialogAction>
        </AlertDialogFooter>
        {items.length > 1 ? (
          <div className="text-center text-xs text-muted-foreground">
            {t("counter", { current: index + 1, total: items.length })}
          </div>
        ) : null}
      </AlertDialogContent>
    </AlertDialog>
  )
}
