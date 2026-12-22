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
import { AnnouncementContent } from "./announcement-content"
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
