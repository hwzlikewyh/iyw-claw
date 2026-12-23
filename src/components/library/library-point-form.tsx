"use client"

import { useState } from "react"
import { useTranslations } from "next-intl"
import { Loader2 } from "lucide-react"
import { Button } from "@/components/ui/button"
import { DialogFooter } from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { Textarea } from "@/components/ui/textarea"

export interface PointFormData {
  title: string
  content: string
  question: string
}
export function PointForm({
  initial,
  busy,
  onCancel,
  onSave,
}: {
  initial: PointFormData
  busy: boolean
  onCancel: () => void
  onSave: (form: PointFormData) => Promise<void>
}) {
  const t = useTranslations("Library")
  const [form, setForm] = useState(initial)
  return (
    <form
      className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto"
      onSubmit={(event) => {
        event.preventDefault()
        void onSave(form)
      }}
    >
      <label className="space-y-1 text-sm">
        <span>{t("sliceTitle")}</span>
        <Input
          value={form.title}
          disabled={busy}
          onChange={(e) => setForm({ ...form, title: e.target.value })}
          maxLength={200}
        />
      </label>
      <label className="space-y-1 text-sm">
        <span>{t("sliceContent")}</span>
        <Textarea
          className="min-h-40 flex-1"
          value={form.content}
          disabled={busy}
          onChange={(e) => setForm({ ...form, content: e.target.value })}
          maxLength={5000}
          required
        />
      </label>
      <label className="space-y-1 text-sm">
        <span>{t("sliceQuestion")}</span>
        <Input
          value={form.question}
          disabled={busy}
          onChange={(e) => setForm({ ...form, question: e.target.value })}
          maxLength={1000}
        />
      </label>
      <DialogFooter>
        <Button
          type="button"
          variant="outline"
          onClick={onCancel}
          disabled={busy}
        >
          {t("cancel")}
        </Button>
        <Button type="submit" disabled={busy || !form.content.trim()}>
          {busy && <Loader2 className="size-4 animate-spin" />}
          {t("save")}
        </Button>
      </DialogFooter>
    </form>
  )
}
