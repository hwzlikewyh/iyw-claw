"use client"

import { useEffect, useState } from "react"
import { useTranslations } from "next-intl"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import { History } from "lucide-react"
import { listConversationsPage } from "@/lib/conversation-pages"
import { toErrorMessage } from "@/lib/app-error"
import type { DbConversationSummary } from "@/lib/types"
import { Button } from "@/components/ui/button"

const PAGE_SIZE = 12
const statuses: Record<string, "active" | "review" | "done" | "cancelled"> = {
  in_progress: "active",
  pending_review: "review",
  completed: "done",
  cancelled: "cancelled",
}

export function RecentWork() {
  const t = useTranslations("UserMemorySettings.map")
  const [open, setOpen] = useState(false)
  return (
    <details
      className="border-b py-3"
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary className="cursor-pointer text-sm font-medium">
        <History className="mr-2 inline size-4" />
        {t("recent")}
      </summary>
      {open && <WorkList />}
    </details>
  )
}

function WorkList() {
  const t = useTranslations("UserMemorySettings.map")
  const loading = useTranslations("UserMemorySettings")
  const [items, setItems] = useState<DbConversationSummary[] | null>(null)
  const [error, setError] = useState("")
  const [attempt, retry] = useState(0)
  useEffect(() => {
    let live = true
    listConversationsPage({ pageSize: PAGE_SIZE, includeChildren: false })
      .then((page) => {
        if (live)
          setItems(
            page.items.filter(
              (item) => item.kind === "regular" && !item.parent_id && item.title
            )
          )
      })
      .catch((cause) => {
        if (live) setError(toErrorMessage(cause))
      })
    return () => {
      live = false
    }
  }, [attempt])
  if (error)
    return (
      <p role="alert">
        {error}
        <Button
          onClick={() => {
            setError("")
            retry(attempt + 1)
          }}
        >
          {t("retry")}
        </Button>
      </p>
    )
  if (!items) return <p role="status">{loading("loading")}</p>
  if (!items.length)
    return <p className="py-2 text-sm text-muted-foreground">{t("empty")}</p>
  return (
    <ul className="mt-2 max-h-60 divide-y overflow-auto">
      {items.map((item) => (
        <li key={item.id}>
          <a
            className="flex items-center gap-2 rounded-md p-2 text-sm hover:bg-muted"
            href={
              "/workspace?" +
              new URLSearchParams({
                conversationId: String(item.id),
                folderId: String(item.folder_id),
                agent: item.agent_type,
              })
            }
          >
            <span className="min-w-0 flex-1 truncate">{item.title}</span>
            <span className="text-xs text-muted-foreground">
              {getAgentDisplayName(item.agent_type)} ·{" "}
              {new Date(item.updated_at).toLocaleDateString()}{" "}
              {statuses[item.status] && t(statuses[item.status])}
            </span>
          </a>
        </li>
      ))}
    </ul>
  )
}
