"use client"

import { useRef, useState } from "react"
import { Megaphone } from "lucide-react"
import { useTranslations } from "next-intl"

import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog"
import { useIywAccount } from "@/contexts/iyw-account-context"
import { markAnnouncementsRead } from "@/lib/api"
import { extractAppCommandError } from "@/lib/app-error"
import { AnnouncementGate } from "./announcement-gate"
import { AnnouncementList } from "./announcement-list"

export function AnnouncementButton({ mobile = false }: { mobile?: boolean }) {
  const { status, profile } = useIywAccount()
  if (status !== "authenticated") return null
  return <AnnouncementMenu key={profile?.user_id} mobile={mobile} />
}

function AnnouncementMenu({ mobile }: { mobile: boolean }) {
  const t = useTranslations("Announcement")
  const [mode, setMode] = useState<"auto" | "browse" | "saving">("auto")
  const viewed = useRef(new Set<string>())

  function changeOpen(open: boolean) {
    if (mode === "saving") return
    if (open || !viewed.current.size) {
      setMode(open ? "browse" : "auto")
      return
    }
    const ids = Array.from(viewed.current)
    viewed.current.clear()
    // 合并记录本次实际展开的公告，待持久化后再恢复自动提醒。
    setMode("saving")
    void markAnnouncementsRead(ids)
      .catch((err) => {
        console.warn(
          "[Announcements] Mark read failed",
          extractAppCommandError(err)?.code
        )
      })
      .finally(() => setMode("auto"))
  }

  return (
    <Dialog open={mode === "browse"} onOpenChange={changeOpen}>
      <DialogTrigger asChild>
        <Button
          variant="ghost"
          size="icon"
          className={mobile ? "size-8" : "size-6"}
          title={t("title")}
          aria-label={t("title")}
        >
          <Megaphone className={mobile ? "size-4" : "size-3.5"} />
        </Button>
      </DialogTrigger>
      <DialogContent aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{t("title")}</DialogTitle>
        </DialogHeader>
        <AnnouncementList onView={(id) => viewed.current.add(id)} />
      </DialogContent>
      {mode === "auto" && <AnnouncementGate />}
    </Dialog>
  )
}
