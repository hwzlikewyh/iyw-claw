"use client"

import { Bot, House, MessagesSquare } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { useBotGroups } from "@/contexts/bot-groups-context"
import type { AppEntry } from "./entries"
import { EntryIcon } from "./rail"
import { useWorkbenchApps } from "./provider"

export function HomePreview({ home }: { home?: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { enabled } = useBotGroups()
  const { pinned, openEntry, setDialog, select } = useWorkbenchApps()
  function open() {
    if (home) return void openEntry(home)
    setDialog(null)
    select("work")
  }
  return (
    <aside className="sticky top-0 hidden space-y-4 self-start rounded-2xl border bg-sidebar p-4 lg:block">
      <h3 className="text-sm font-semibold">{t("preview")}</h3>
      <div className="flex h-60 overflow-hidden rounded-xl border bg-background">
        <div className="flex flex-col items-center gap-3 overflow-hidden border-r px-3 py-4 text-muted-foreground [&>svg]:size-4">
          <House />
          {enabled && (
            <>
              <Bot />
              <MessagesSquare />
            </>
          )}
          {pinned("rail").map((entry) => (
            <EntryIcon key={entry.id} entry={entry} compact />
          ))}
        </div>
        <div className="flex min-w-0 flex-1 flex-col items-center justify-center gap-2 p-4 text-center">
          {home ? (
            <EntryIcon entry={home} />
          ) : (
            <House className="text-primary" />
          )}
          <strong className="max-w-full truncate text-sm">
            {home?.label ?? t("workspace")}
          </strong>
          {home && (
            <span className="text-xs text-muted-foreground">
              {t(home.mode)}
            </span>
          )}
        </div>
      </div>
      <Button className="w-full" onClick={open}>
        {t("open")}
      </Button>
      <p className="text-xs leading-5 text-muted-foreground">
        {t("previewHint")}
      </p>
    </aside>
  )
}

export function HomeChoice({
  home,
  items,
}: {
  home?: AppEntry
  items: AppEntry[]
}) {
  const t = useTranslations("WorkbenchApps")
  const { preferences, catalog } = useWorkbenchApps()
  return (
    <>
      <label className="flex items-center justify-between gap-3 rounded-xl border bg-sidebar p-4 text-sm font-medium">
        <span className="shrink-0">{t("startup")}</span>
        <select
          className="w-3/5 min-w-0 truncate rounded-lg border bg-background p-2 text-xs focus-visible:ring-2 focus-visible:ring-ring"
          value={home?.id ?? ""}
          onChange={(e) => preferences.setHome(e.target.value || null)}
        >
          <option value="">{t("workspace")}</option>
          {items.map((item) => (
            <option key={item.id} value={item.id}>
              {item.label}
              {item.project && ` · ${item.app.label}`}
            </option>
          ))}
        </select>
      </label>
      {!catalog.loading && !home && preferences.home && (
        <div role="status" className="text-xs text-muted-foreground">
          {t("missing")}{" "}
          <Button
            variant="link"
            size="sm"
            onClick={() => preferences.setHome(null)}
          >
            {t("noHome")}
          </Button>
        </div>
      )}
    </>
  )
}
