"use client"

import { useState } from "react"
import { Check, LayoutGrid, Plus, Search, Settings, X } from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { notifySkillMarketInstallationsChanged } from "@/lib/skill-market-installation-events"
import { useWorkbenchApps } from "./provider"
import { EntryIcon } from "./entry-icon"
import type { AppEntry } from "./entries"

function usePin(entry: AppEntry) {
  const t = useTranslations("WorkbenchApps")
  const { preferences, entries } = useWorkbenchApps()
  const { id, label, project } = entry
  const placement = preferences.pins.find((p) => p.id === id)?.placement
  const pinned = placement === "rail"
  const description = project
    ? t("item", { name: entries.get(project.appId)?.label ?? entry.app.label })
    : t(entry.mode)
  const name = t(
    pinned
      ? "unpinNamed"
      : placement === "workspace"
        ? "moveNamed"
        : "pinNamed",
    { name: label }
  )
  function change() {
    preferences.place(id, pinned ? "none" : "rail")
    toast.success(
      t(pinned ? "removed" : placement === "workspace" ? "moved" : "added", {
        name: label,
      })
    )
  }
  return { label, name, description, pinned, placement, change }
}

function AddRow({ entry }: { entry: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { label, name, description, pinned, placement, change } = usePin(entry)
  return (
    <div className="flex min-h-[58px] items-center gap-2.5 px-0.5">
      <EntryIcon entry={entry} />
      <div className="min-w-0 flex-1">
        <div className="truncate text-[13px] font-medium" title={label}>
          {label}
        </div>
        <div className="truncate text-xs text-muted-foreground">
          {description}
          {placement === "workspace" && t("inPinned")}
        </div>
      </div>
      <Button
        type="button"
        variant={pinned ? "ghost" : "outline"}
        size="sm"
        title={name}
        aria-label={name}
        aria-pressed={pinned}
        onClick={change}
        className="group/pin h-[30px] min-w-[70px] rounded-lg px-2 text-xs text-primary aria-pressed:text-muted-foreground"
      >
        {pinned ? (
          <>
            <Check className="size-3.5 group-hover/pin:hidden" />
            <span className="group-hover/pin:hidden">{t("hasPin")}</span>
            <span className="hidden group-hover/pin:inline">{t("remove")}</span>
          </>
        ) : (
          <>
            <Plus className="size-3.5" />
            {t("pin")}
          </>
        )}
      </Button>
    </div>
  )
}

type FilterProps = {
  query: string
  setQuery: (value: string) => void
  project: boolean
  setProject: (value: boolean) => void
}
function AddFilter({ query, setQuery, project, setProject }: FilterProps) {
  const t = useTranslations("WorkbenchApps")
  return (
    <>
      <label className="relative block">
        <Search className="absolute left-2.5 top-2.5 size-4 text-muted-foreground" />
        <Input
          type="search"
          className="h-9 rounded-lg pl-9 text-[13px]"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          aria-label={t("filter")}
          placeholder={t("filter")}
        />
      </label>
      {!query.trim() && (
        <div
          className="mt-1 flex gap-4 border-b"
          role="group"
          aria-label={t("positions")}
        >
          {([false, true] as const).map((p) => (
            <button
              key={String(p)}
              type="button"
              aria-pressed={p === project}
              onClick={() => setProject(p)}
              className="border-b-2 border-transparent px-1 py-2 text-[13px] text-muted-foreground aria-pressed:border-primary aria-pressed:font-medium aria-pressed:text-primary"
            >
              {t(p ? "projects" : "plugins")}
            </button>
          ))}
        </div>
      )}
    </>
  )
}

function useFilteredEntries(query: string, project: boolean) {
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
  const showCreate =
    create &&
    !q &&
    project &&
    apps.catalog.apps.some((entry) => entry.mode === "project")
  return { items, showCreate, q }
}

function AddList({ close }: { close: () => void }) {
  const t = useTranslations("WorkbenchApps")
  const apps = useWorkbenchApps()
  const [project, setProject] = useState(false)
  const [query, setQuery] = useState("")
  const { items, showCreate, q } = useFilteredEntries(query, project)
  if (apps.catalog.loading) return <p role="status">{t("loading")}</p>
  if (apps.catalog.failed)
    return (
      <button onClick={notifySkillMarketInstallationsChanged}>
        {t("failed")}
      </button>
    )
  return (
    <>
      <AddFilter
        query={query}
        setQuery={setQuery}
        project={project}
        setProject={setProject}
      />
      <div className="min-h-20 max-h-[min(49dvh,346px)] overflow-y-auto overscroll-contain [scrollbar-width:thin]">
        {items.map((entry) => (
          <AddRow entry={entry} key={entry.id} />
        ))}
        {!items.length && (
          <p
            role="status"
            className="p-4 text-center text-[13px] text-muted-foreground"
          >
            {t(q ? "noMatches" : project ? "noProjects" : "noApps")}
          </p>
        )}
        {showCreate && (
          <Button
            className="my-1 w-full rounded-lg text-[13px] text-primary"
            variant="ghost"
            onClick={() => {
              close()
              apps.setDialog({ kind: "project" })
            }}
          >
            <Plus />
            {t("createFromApp")}
          </Button>
        )}
      </div>
    </>
  )
}

function AddFooter({ close }: { close: () => void }) {
  const t = useTranslations("WorkbenchApps")
  const { setDialog } = useWorkbenchApps()
  const { openPluginMarket } = useWorkbenchRoute()
  return (
    <footer className="flex flex-wrap justify-between border-t pt-2">
      <Button
        size="sm"
        variant="ghost"
        className="rounded-lg px-1.5 text-xs"
        onClick={() => {
          close()
          openPluginMarket()
        }}
      >
        <LayoutGrid />
        {t("market")}
      </Button>
      <Button
        size="sm"
        variant="ghost"
        className="rounded-lg px-1.5 text-xs text-primary"
        onClick={() => {
          close()
          setDialog({ kind: "settings" })
        }}
      >
        <Settings />
        {t("sortAndHome")}
      </Button>
    </footer>
  )
}

function focusSearch(event: Event) {
  if (!(event.currentTarget instanceof HTMLElement)) return
  const input = event.currentTarget.querySelector("input")
  if (!input) return
  event.preventDefault()
  input.focus()
}

export function AddShortcut() {
  const [open, setOpen] = useState(false)
  const t = useTranslations("WorkbenchApps")
  const { scope, preferences } = useWorkbenchApps()
  const close = () => setOpen(false)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          aria-label={t("addToRail")}
          title={t("addToRail")}
          className="flex h-[54px] w-full shrink-0 flex-col items-center justify-center gap-1 rounded-xl text-[11px] text-muted-foreground hover:bg-accent hover:text-primary aria-expanded:bg-primary/10 aria-expanded:text-primary"
        >
          <Plus className="size-7 rounded-[9px] border border-dashed border-current/60 p-1" />
          {t("pin")}
        </button>
      </PopoverTrigger>
      <PopoverContent
        side="right"
        align="start"
        sideOffset={12}
        collisionPadding={8}
        className="w-[min(356px,calc(100vw-5rem))] max-h-[var(--radix-popover-content-available-height)] gap-2 overflow-y-auto rounded-2xl border p-3.5 shadow-lg"
        aria-label={t("addToRail")}
        onOpenAutoFocus={focusSearch}
      >
        <header className="flex items-center justify-between">
          <h2 className="text-base font-semibold">{t("addToRail")}</h2>
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label={t("close")}
            onClick={close}
          >
            <X />
          </Button>
        </header>
        <AddList key={scope} close={close} />
        {preferences.temporary && (
          <p className="text-xs text-muted-foreground" role="status">
            {t("temporary")}
          </p>
        )}
        <AddFooter close={close} />
      </PopoverContent>
    </Popover>
  )
}
