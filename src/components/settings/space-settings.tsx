"use client"
import { useConversationWorkspace } from "@/stores/conversation-archive"
import { useEffect, useState, useSyncExternalStore } from "react"
import { HardDrive } from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { getTransport, onTransportChange } from "@/lib/transport"
import { listAllConversations } from "@/lib/api"
import { formatConversationTitle } from "@/lib/conversation-title"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogTitle,
  DialogDescription,
} from "@/components/ui/dialog"
import { SettingsPageHeader, SettingsPageLayout } from "./settings-ui"

type Item = { id: number; bytes: number; generation: string }
type Space = {
  work: number | null
  attachments: number | null
  artifacts: number | null
  cache: Item[]
  cleared: number
}
const protectedGroups = ["work", "artifacts", "attachments"] as const
const units = ["B", "KiB", "MiB", "GiB", "TiB"]
function format(bytes: number | null) {
  if (bytes === null) return "—"
  let index = 0
  while (bytes >= 1024 && index < units.length - 1) {
    index++
    bytes /= 1024
  }
  return (
    bytes.toLocaleString(undefined, { maximumFractionDigits: 2 }) +
    " " +
    units[index]
  )
}
function sum(items: Item[]) {
  return items.reduce((total, row) => total + row.bytes, 0)
}
function useScan() {
  const [space, setSpace] = useState<Space>()
  const [names, setNames] = useState(new Map<number, string>())
  const [busy, setBusy] = useState(true)
  const [failed, setFailed] = useState(false)
  const [version, setVersion] = useState(0)
  const transport = useSyncExternalStore(
    onTransportChange,
    getTransport,
    () => null
  )
  useEffect(() => {
    if (!transport) return
    let active = true
    void Promise.all([
      transport.call<Space>("conversation_space", { generations: [] }),
      listAllConversations(),
    ])
      .then(([data, rows]) => {
        if (!active) return
        setFailed(false)
        setSpace(data)
        setNames(
          new Map(
            rows.map((row) => [row.id, formatConversationTitle(row.title)])
          )
        )
      })
      .catch(() => {
        if (active) setFailed(true)
      })
      .finally(() => {
        if (active) setBusy(false)
      })
    return () => {
      active = false
    }
  }, [transport, version])
  return {
    space,
    names,
    busy,
    failed,
    transport,
    setSpace,
    setBusy,
    setFailed,
    reload: () => {
      setBusy(true)
      setFailed(false)
      setVersion((x) => x + 1)
    },
  }
}
function useSpace() {
  const t = useTranslations("ConversationSpace")
  const {
    space,
    names,
    busy,
    failed,
    transport,
    setSpace,
    setBusy,
    setFailed,
    reload,
  } = useScan()
  const clear = async (items: Item[]) => {
    if (busy || !transport || transport !== getTransport()) return
    setBusy(true)
    try {
      const result = await transport.call<Space>("conversation_space", {
        generations: items.map((item) => item.generation),
      })
      if (transport !== getTransport()) return
      setSpace(result)
      toast.success(t("result", { size: format(result.cleared) }))
    } catch {
      setFailed(true)
      toast.error(t("failed"))
    } finally {
      setBusy(false)
    }
  }
  return {
    space,
    names,
    clear,
    busy,
    failed,
    reload,
  }
}
export function SpaceSettings() {
  return <WorkspaceSettings key={useConversationWorkspace()} />
}
function WorkspaceSettings() {
  const t = useTranslations("ConversationSpace")
  const { space, names, clear, busy, failed, reload } = useSpace()
  const [pending, setPending] = useState<Item[]>([])
  return (
    <SettingsPageLayout>
      <SettingsPageHeader
        icon={HardDrive}
        title={t("title")}
        description={t("description")}
        action={
          <Button variant="outline" disabled={busy} onClick={reload}>
            {t("refresh")}
          </Button>
        }
      />
      {busy && <p role="status">{t("loading")}</p>}
      {failed ? (
        <p role="alert">{t("failed")}</p>
      ) : (
        space && (
          <>
            <section className="space-y-3 rounded-xl border p-4">
              <h3 className="text-sm font-semibold">{t("protected")}</h3>
              {protectedGroups.map((group) => (
                <div key={group} className="flex justify-between gap-2 text-sm">
                  <span>{t(group)}</span>
                  <span className="tabular-nums">{format(space[group])}</span>
                </div>
              ))}
              <p className="text-xs text-muted-foreground">{t("hint")}</p>
            </section>
            <CacheRows
              cache={space.cache.filter((item) => names.has(item.id))}
              names={names}
              busy={busy}
              select={setPending}
            />
          </>
        )
      )}
      <ClearDialog
        pending={pending}
        setPending={setPending}
        clear={clear}
        busy={busy}
      />
    </SettingsPageLayout>
  )
}
function CacheRows({
  cache,
  names,
  busy,
  select,
}: {
  cache: Item[]
  names: Map<number, string>
  busy: boolean
  select: (items: Item[]) => void
}) {
  const t = useTranslations("ConversationSpace")
  return (
    <section className="space-y-3 rounded-xl border p-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h3 className="text-sm font-semibold">
          {t("cache")} · {format(sum(cache))}
        </h3>
        <Button disabled={busy || !cache.length} onClick={() => select(cache)}>
          {t("all")}
        </Button>
      </div>
      <p className="text-xs text-muted-foreground">{t("detail")}</p>
      {!cache.length && (
        <p className="py-4 text-center text-sm">{t("empty")}</p>
      )}
      <div className="divide-y">
        {cache
          .sort((a, b) => b.bytes - a.bytes)
          .map((row) => (
            <div
              key={row.generation}
              className="flex items-center gap-3 py-3 text-sm"
            >
              <span className="min-w-0 flex-1 truncate">
                {names.get(row.id) || t("unnamed", { id: row.id })}
              </span>
              <span className="tabular-nums text-muted-foreground">
                {format(row.bytes)}
              </span>
              <Button
                size="sm"
                variant="outline"
                disabled={busy}
                onClick={() => select([row])}
              >
                {t("clean")}
              </Button>
            </div>
          ))}
      </div>
    </section>
  )
}

function ClearDialog({
  pending,
  setPending,
  clear,
  busy,
}: {
  pending: Item[]
  setPending: (items: Item[]) => void
  clear: (items: Item[]) => Promise<void>
  busy: boolean
}) {
  const t = useTranslations("ConversationSpace")
  return (
    <Dialog
      open={pending.length > 0}
      onOpenChange={(open) => {
        if (!open) setPending([])
      }}
    >
      <DialogContent>
        <DialogTitle>
          {t("confirm", {
            count: pending.length,
            size: format(sum(pending)),
          })}
        </DialogTitle>
        <DialogDescription>{t("detail")}</DialogDescription>
        <div className="flex justify-end gap-2">
          <Button variant="outline" onClick={() => setPending([])}>
            {t("cancel")}
          </Button>
          <Button
            disabled={busy}
            onClick={() => {
              void clear(pending)
              setPending([])
            }}
          >
            {t("clean")}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}
