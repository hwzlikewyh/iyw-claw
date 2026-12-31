"use client"

import { useState } from "react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog"
import { Textarea } from "@/components/ui/textarea"
import type { AppEntry } from "./entries"
import { useWorkbenchApps } from "./provider"

type Notes = { goal: string; draft: string }
const empty: Notes = { goal: "", draft: "" }
function readNotes(key: string) {
  try {
    const raw = localStorage.getItem(key)
    const value = raw ? (JSON.parse(raw) as Notes) : empty
    if (typeof value?.goal === "string" && typeof value?.draft === "string")
      return value
  } catch {
    return null
  }
  return null
}

function useNotes(key: string) {
  const [value, set] = useState(() => readNotes(key))
  const [failed, setFailed] = useState(false)
  function update(notes: Notes) {
    set(notes)
    try {
      localStorage.setItem(key, JSON.stringify(notes))
      setFailed(false)
    } catch {
      setFailed(true)
    }
  }
  return { value, failed, update }
}

function NotesFields({
  film,
  value,
  update,
}: {
  film: boolean
  value: Notes
  update: (notes: Notes) => void
}) {
  const t = useTranslations("WorkbenchApps")
  return (
    <>
      <label className="space-y-2 text-[13px] font-medium">
        {t(film ? "creativeGoal" : "goal")}
        <Textarea
          autoFocus
          rows={3}
          value={value.goal}
          onChange={(e) => update({ ...value, goal: e.target.value })}
          className="min-h-24 rounded-lg font-normal"
        />
      </label>
      <label className="space-y-2 text-[13px] font-medium">
        {t(film ? "shots" : "projectDraft")}
        <Textarea
          rows={5}
          value={value.draft}
          onChange={(e) => update({ ...value, draft: e.target.value })}
          className="min-h-32 rounded-lg font-normal"
        />
      </label>
    </>
  )
}

export function ProjectNotes({ entry }: { entry: AppEntry }) {
  const { scope, setDialog } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  const key = scope + ".notes." + entry.id
  const { value, failed, update } = useNotes(key)
  const film = entry.app.pluginSlug === "iyw-openfilm"
  const close = () => setDialog(null)
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !failed) close()
      }}
    >
      <DialogContent
        showCloseButton={!failed}
        className="max-h-[90dvh] overflow-y-auto rounded-[18px]"
      >
        <DialogTitle className="truncate pr-6">
          {t("notes")} · {entry.label}
        </DialogTitle>
        {value && <NotesFields film={film} value={value} update={update} />}
        <div className="flex items-center justify-between gap-3">
          <DialogDescription role="status" className="text-xs">
            {t(!value ? "failed" : failed ? "notesFailed" : "saved")}
          </DialogDescription>
          <Button className="rounded-lg" onClick={close}>
            {t(failed ? "close" : "done")}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}
