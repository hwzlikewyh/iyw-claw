"use client"

import { useState } from "react"
import { ChevronRight, FolderClosed, FolderOpen } from "lucide-react"
import { useTranslations } from "next-intl"
import { useProjectActions } from "@/components/layout/use-new-project"
import { Input } from "@/components/ui/input"
import { isLocalDesktop } from "@/lib/platform"
import { useWorkbenchApps } from "./provider"

const SEARCH_THRESHOLD = 4

export function ExistingProjects({ busy }: { busy: boolean }) {
  const t = useTranslations("WorkbenchApps")
  const { setDialog, select } = useWorkbenchApps()
  const { addProject, pending } = useProjectActions()
  async function openFolder() {
    if (await addProject()) {
      setDialog(null)
      select("work", false)
    }
  }
  return (
    <section className="space-y-2 border-t bg-muted/25 px-4 py-4 sm:px-6">
      <div className="flex items-center justify-between gap-2">
        <h3 className="text-[13px] font-semibold">{t("recent")}</h3>
        <button
          type="button"
          disabled={pending || busy}
          onClick={openFolder}
          title={t("regular")}
          className="flex items-center gap-1.5 rounded-md px-1.5 py-1 text-xs text-primary hover:bg-primary/10 disabled:opacity-50"
        >
          <FolderOpen className="size-4" />
          {t(isLocalDesktop() ? "local" : "remote")}
        </button>
      </div>
      <RecentProjects locked={busy || pending} />
    </section>
  )
}

function useRecentProjects(query: string) {
  const { entries } = useWorkbenchApps()
  const label = (id: string) => entries.get(id)?.label ?? ""
  const recent = [...entries.values()].flatMap((entry) =>
    entry.project ? [{ entry, creator: label(entry.project.appId) }] : []
  )
  const q = query.trim().toLocaleLowerCase()
  const rows = recent.filter(({ entry, creator }) =>
    [entry.label, creator].some((text) => text.toLocaleLowerCase().includes(q))
  )
  return { rows, q, recent }
}

function RecentProjects({ locked }: { locked: boolean }) {
  const t = useTranslations("WorkbenchApps")
  const { openEntry } = useWorkbenchApps()
  const [query, setQuery] = useState("")
  const { rows, q, recent } = useRecentProjects(query)
  return (
    <>
      {recent.length > SEARCH_THRESHOLD && (
        <Input
          type="search"
          value={query}
          placeholder={t("filter")}
          aria-label={t("filter")}
          onChange={(event) => setQuery(event.target.value)}
          className="h-9 rounded-lg bg-background text-[13px]"
        />
      )}
      <div className="max-h-40 overflow-y-auto [scrollbar-width:thin]">
        {rows.map(({ entry: item, creator }) => (
          <button
            key={item.id}
            disabled={locked}
            type="button"
            title={item.label}
            onClick={() => void openEntry(item)}
            className="flex h-10 w-full items-center gap-2.5 rounded-lg px-2 text-left text-[13px] hover:bg-accent disabled:opacity-50"
          >
            <FolderClosed className="size-4 text-muted-foreground" />
            <span className="min-w-0 flex-1 truncate">{item.label}</span>
            <span className="max-w-[45%] truncate text-xs text-muted-foreground">
              {creator}
            </span>
            <ChevronRight className="size-3.5 text-muted-foreground" />
          </button>
        ))}
        {!rows.length && (
          <p role="status" className="p-2 text-xs text-muted-foreground">
            {t(q ? "noMatches" : "noProjects")}
          </p>
        )}
      </div>
    </>
  )
}
