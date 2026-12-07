"use client"

import { useCallback, useEffect, useState } from "react"
import { useTranslations } from "next-intl"
import { ShieldCheck } from "lucide-react"
import { useAcpEvent } from "@/contexts/acp-connections-context"
import { getTransport } from "@/lib/transport"
import { Button } from "@/components/ui/button"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"

interface Decision {
  request_id: string
  tool: string
  kind: string
  option: string
  answered_at: string
}

export function PermissionHistory({
  conversationId,
  connectionId,
}: {
  conversationId: number
  connectionId?: string | null
}) {
  const t = useTranslations("ConversationFeatures")
  const [open, setOpen] = useState(false)
  const [revision, setRevision] = useState(0)
  const [result, setResult] = useState<{
    scope: string
    rows?: Decision[]
  } | null>(null)
  const scope = JSON.stringify([conversationId, connectionId, revision])
  const rows = result?.scope === scope ? result.rows : null
  const error = result?.scope === scope && !result.rows
  useAcpEvent(
    useCallback(
      (event) => {
        if (
          open &&
          event.connection_id === connectionId &&
          event.type === "permission_resolved"
        )
          setRevision((n) => n + 1)
      },
      [connectionId, open]
    )
  )
  useEffect(() => {
    if (!open) return
    let current = true
    void getTransport()
      .call<Decision[]>("list_permission_decisions", { conversationId })
      .then(
        (values) => {
          if (current) setResult({ scope, rows: values })
        },
        () => {
          if (current) setResult({ scope })
        }
      )
    return () => {
      current = false
    }
  }, [conversationId, open, scope])
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        if (next) setRevision((n) => n + 1)
        setOpen(next)
      }}
    >
      <PopoverTrigger asChild>
        <Button
          type="button"
          size="icon-sm"
          variant="ghost"
          title={t("permissions")}
          aria-label={t("permissions")}
        >
          <ShieldCheck className="size-4" />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" className="max-h-80 overflow-auto">
        <h3 className="mb-2 text-sm font-semibold">{t("permissions")}</h3>
        {error ? (
          <button type="button" onClick={() => setRevision((n) => n + 1)}>
            {t("retry")}
          </button>
        ) : rows?.length ? (
          <ul className="space-y-2">
            {rows.map((row) => (
              <li key={row.request_id + row.answered_at} className="text-sm">
                <span className="break-words">{row.tool}</span>
                <div className="text-xs text-muted-foreground">
                  {row.option || row.kind} ·{" "}
                  <time dateTime={row.answered_at}>
                    {new Date(row.answered_at).toLocaleString()}
                  </time>
                </div>
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-sm text-muted-foreground">
            {t(rows ? "noPermissions" : "loading")}
          </p>
        )}
      </PopoverContent>
    </Popover>
  )
}
