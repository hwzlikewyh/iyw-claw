"use client"

import { ArrowUpCircle } from "lucide-react"
import { useTranslations } from "next-intl"
import { PluginIcon } from "@/components/layout/plugin-icon"
import { requestAppUpdateDialog } from "@/components/layout/sidebar-update-event"
import { Button } from "@/components/ui/button"
import { useBrandVisibility } from "@/lib/brand-visibility"
import type { PluginPanelChoice } from "@/lib/plugin-panel"
import { useWorkbenchApps } from "./provider"

export function useFilteredEntries(query: string, project: boolean) {
  const t = useTranslations("WorkbenchApps")
  const apps = useWorkbenchApps()
  const create = useBrandVisibility()("projects.add")
  const q = query.trim().toLocaleLowerCase()
  const items = [...apps.entries.values()].filter((entry) => {
    if (!create && entry.mode === "project" && !entry.project) return false
    if (!q) return project === !!entry.project
    return [entry.label, entry.app.label, t(entry.mode)].some((text) =>
      text.toLocaleLowerCase().includes(q)
    )
  })
  const updates = apps.catalog.updates.filter(({ app, mode }) => {
    if (!create && mode === "project") return false
    if (!q) return !project
    return [app.label, app.pluginSlug, t(mode)].some((text) =>
      text.toLocaleLowerCase().includes(q)
    )
  })
  const showCreate =
    create &&
    !q &&
    project &&
    apps.catalog.apps.some((entry) => entry.mode === "project")
  return { items, updates, showCreate, q }
}

type UpdateProps = {
  app: PluginPanelChoice
  minimum: string
  close: () => void
}

export function UpdateRow({ app, minimum, close }: UpdateProps) {
  const t = useTranslations("WorkbenchApps")
  const detail = t("requiredVersion", { version: app.version, minimum })
  return (
    <div className="flex min-h-[58px] items-center gap-2.5 px-0.5">
      <PluginIcon
        slug={app.pluginSlug}
        label={app.label}
        className="size-[30px] shrink-0 rounded-[9px]"
      />
      <div className="min-w-0 flex-1">
        <div className="truncate text-[13px] font-medium" title={app.label}>
          {app.label}
        </div>
        <div className="text-xs text-muted-foreground">{detail}</div>
      </div>
      <Button
        type="button"
        variant="outline"
        size="sm"
        aria-label={t("updateNamed", { name: app.label })}
        onClick={() => {
          close()
          requestAppUpdateDialog()
        }}
        className="h-[30px] min-w-[70px] rounded-lg px-2 text-xs text-primary"
      >
        <ArrowUpCircle className="size-3.5" />
        {t("viewUpdates")}
      </Button>
    </div>
  )
}
