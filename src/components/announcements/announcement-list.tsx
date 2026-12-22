"use client"

import { useEffect, useState } from "react"
import { useTranslations } from "next-intl"

import { Button } from "@/components/ui/button"
import { listAnnouncements } from "@/lib/api"
import { extractAppCommandError } from "@/lib/app-error"
import type { AnnouncementItem } from "@/lib/types"
import { AnnouncementContent } from "./announcement-content"

function useAnnouncementList() {
  const [result, setResult] = useState<
    AnnouncementItem[] | "loading" | "error"
  >("loading")
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    let active = true
    void listAnnouncements().then(
      (items) => {
        if (active) setResult(items)
      },
      (err) => {
        if (!active) return
        console.warn(
          "[Announcements] List failed",
          extractAppCommandError(err)?.code
        )
        setResult("error")
      }
    )
    return () => {
      active = false
    }
  }, [attempt])

  function retry() {
    setResult("loading")
    setAttempt((n) => n + 1)
  }
  return { result, retry }
}

export function AnnouncementList({ onView }: { onView: (id: string) => void }) {
  const t = useTranslations("Announcement")
  const { result, retry } = useAnnouncementList()
  if (result === "error") {
    return (
      <div className="flex items-center justify-between gap-2">
        <p role="alert">{t("loadFailed")}</p>
        <Button variant="outline" onClick={retry}>
          {t("retry")}
        </Button>
      </div>
    )
  }
  if (result === "loading" || !result.length) {
    return (
      <p role="status" className="text-sm text-muted-foreground">
        {t(result === "loading" ? "loading" : "empty")}
      </p>
    )
  }
  return (
    <div className="divide-y">
      {result.map((item) => (
        <AnnouncementRow key={item.id} item={item} onView={onView} />
      ))}
    </div>
  )
}

function AnnouncementRow({
  item,
  onView,
}: {
  item: AnnouncementItem
  onView: (id: string) => void
}) {
  const [expanded, setExpanded] = useState(false)
  return (
    <details
      className="py-2"
      onToggle={(event) => {
        const open = event.currentTarget.open
        setExpanded(open)
        if (open) onView(item.id)
      }}
    >
      <summary className="cursor-pointer wrap-anywhere rounded-sm py-1 text-sm font-medium">
        {item.title}
      </summary>
      {expanded && (
        <div className="space-y-2 pt-2 wrap-anywhere">
          {item.summary && <p className="text-sm">{item.summary}</p>}
          <AnnouncementContent item={item} />
        </div>
      )}
    </details>
  )
}
