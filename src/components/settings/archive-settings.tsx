"use client"
import { useEffect, useMemo, useState } from "react"
import { Archive } from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { listAllConversations } from "@/lib/api"
import type { DbConversationSummary } from "@/lib/types"
import {
  useConversationWorkspace,
  useArchiveSync,
  archivePeriods,
  updateArchive,
  useArchive,
  type ArchivePeriod,
} from "@/stores/conversation-archive"
import { Button } from "@/components/ui/button"
import { SettingsPageHeader, SettingsPageLayout } from "./settings-ui"

import { ArchiveList, History } from "./archive-list"
function useArchiveRows() {
  useArchiveSync(false)
  const { archived, ready, error } = useArchive()
  const [rows, setRows] = useState<DbConversationSummary[]>([])
  const [loading, setLoading] = useState(true)
  const [failed, setFailed] = useState(false)
  const [version, setVersion] = useState(0)
  useEffect(() => {
    let active = true
    const load = async () => {
      setLoading(true)
      setFailed(false)
      try {
        if (!ready) return
        const list = await listAllConversations()
        if (active) setRows(list)
      } catch {
        if (active) setFailed(true)
      } finally {
        if (active) setLoading(false)
      }
    }
    void load()
    return () => {
      active = false
    }
  }, [version, ready, archived])
  const filtered = useMemo(
    () =>
      rows
        .filter((r) => archived[r.id])
        .sort(
          (a, b) => Date.parse(archived[b.id]) - Date.parse(archived[a.id])
        ),
    [rows, archived]
  )
  return {
    rows: filtered,
    loading: loading || !ready,
    failed: failed || error,
    retry: () =>
      void updateArchive({ action: "read" })
        .then(() => setVersion((x) => x + 1))
        .catch(() => setFailed(true)),
  }
}

function ArchivePeriodPicker({
  busy,
  onChange,
}: {
  busy: boolean
  onChange: (days: ArchivePeriod) => void
}) {
  const t = useTranslations("ConversationArchive")
  const days = useArchive((s) => s.days)
  return (
    <label className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-4 text-sm">
      <span className="min-w-48 flex-1">
        <b>{t("auto")}</b>
        <span className="mt-1 block text-xs leading-relaxed text-muted-foreground">
          {t("policy")}
        </span>
      </span>
      <select
        className="rounded-md border bg-background px-3 py-2"
        aria-label={t("auto")}
        disabled={busy}
        value={days}
        onChange={(event) =>
          onChange(Number(event.target.value) as ArchivePeriod)
        }
      >
        {archivePeriods.map((n) => (
          <option key={n} value={n}>
            {n ? t("days", { days: n }) : t("never")}
          </option>
        ))}
      </select>
    </label>
  )
}

function useArchiveActions() {
  const t = useTranslations("ConversationArchive")

  const [busy, setBusy] = useState(false)
  const [preview, setPreview] = useState<DbConversationSummary | null>(null)
  const save = async (request: Parameters<typeof updateArchive>[0]) => {
    setBusy(true)
    try {
      await updateArchive(request)
      if (request.action === "restore") {
        setPreview(null)
        toast.success(t("restored", { count: request.ids.length }))
      }
    } catch {
      toast.error(t("failed"))
    } finally {
      setBusy(false)
    }
  }
  const restore = (ids: number[]) => void save({ action: "restore", ids })
  return { busy, preview, setPreview, restore, save }
}
export function ArchiveSettings() {
  return <WorkspaceSettings key={useConversationWorkspace()} />
}
function WorkspaceSettings() {
  const t = useTranslations("ConversationArchive")
  const { rows, loading, failed, retry } = useArchiveRows()
  const { busy, preview, setPreview, restore, save } = useArchiveActions()
  return (
    <SettingsPageLayout>
      <SettingsPageHeader
        icon={Archive}
        title={t("title")}
        description={t("description")}
        action={
          <Button variant="outline" size="sm" disabled={busy} onClick={retry}>
            {t("refresh")}
          </Button>
        }
      />
      <ArchivePeriodPicker
        busy={busy || failed || loading}
        onChange={(days) => void save({ action: "set_days", days })}
      />
      {failed ? (
        <p role="alert">{t("failed")}</p>
      ) : loading ? (
        <p role="status">{t("loading")}</p>
      ) : (
        <ArchiveList
          rows={rows}
          busy={busy}
          preview={setPreview}
          restore={restore}
        />
      )}
      {preview && (
        <History
          key={preview.id}
          row={preview}
          close={() => setPreview(null)}
          restore={() => restore([preview.id])}
          busy={busy}
        />
      )}
    </SettingsPageLayout>
  )
}
