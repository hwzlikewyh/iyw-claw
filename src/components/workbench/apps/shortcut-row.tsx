"use client"

import { useEffect, useRef } from "react"
import { ChevronDown, House, Minus, PanelLeft, Pin, Plus } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { notifySkillMarketInstallationsChanged } from "@/lib/skill-market-installation-events"
import { cn } from "@/lib/utils"
import type { AppEntry, Placement } from "./entries"
import { EntryIcon } from "./entry-icon"
import { useWorkbenchApps } from "./provider"

const placements = ["rail", "workspace", "none"] as const
const icons = { rail: PanelLeft, workspace: Pin, none: Minus }
const settingsColumns =
  "grid grid-cols-[minmax(0,1fr)_9rem_7rem] items-center gap-3 px-2 max-sm:grid-cols-[minmax(0,1fr)_6.5rem_2.75rem] max-sm:gap-1 max-sm:px-0 max-[420px]:grid-cols-[minmax(0,1fr)_5rem_2.75rem]"

type RowProps = { entry: AppEntry; choice: Placement; projects: AppEntry[] }

function EntryPlacement({ entry, choice }: Pick<RowProps, "entry" | "choice">) {
  const t = useTranslations("WorkbenchApps")
  const { preferences } = useWorkbenchApps()

  const Icon = icons[choice]
  return (
    <label
      className={cn(
        "relative flex min-w-0 items-center gap-2 rounded-lg px-2 py-2 text-[13px] hover:bg-muted focus-within:ring-2 focus-within:ring-ring max-sm:min-h-11 max-sm:gap-1 max-sm:px-1 max-sm:text-xs",
        choice === "none" ? "text-muted-foreground" : "text-foreground"
      )}
    >
      <Icon
        aria-hidden
        className={cn(
          "size-3.5 shrink-0 max-[420px]:hidden",
          choice !== "none" && "text-primary"
        )}
      />
      <span className="min-w-0 flex-1 truncate">
        {t(choice === "workspace" ? "pinned" : choice)}
      </span>
      <ChevronDown
        aria-hidden
        className="size-3.5 shrink-0 text-muted-foreground"
      />
      <select
        className="absolute inset-0 size-full cursor-pointer opacity-0"
        title={t(choice === "workspace" ? "pinned" : choice)}
        value={choice}
        aria-label={t("where", { name: entry.label })}
        onChange={(event) =>
          preferences.place(entry.id, event.target.value as Placement)
        }
      >
        {placements.map((mode) => (
          <option key={mode} value={mode}>
            {t(mode === "workspace" ? "pinned" : mode)}
          </option>
        ))}
      </select>
    </label>
  )
}

function CreateHomeProject({ entry }: { entry: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { openEntry } = useWorkbenchApps()
  return (
    <Button
      variant="ghost"
      size="sm"
      title={t("homeProject")}
      aria-label={entry.label + " · " + t("create")}
      className="min-w-0 gap-1 px-1 text-xs text-muted-foreground max-sm:size-11"
      onClick={() => void openEntry(entry)}
    >
      <Plus />
      <span className="truncate max-sm:sr-only">{t("newProjectShort")}</span>
    </Button>
  )
}

function ProjectHome({
  entry,
  projects,
}: Pick<RowProps, "entry" | "projects">) {
  const t = useTranslations("WorkbenchApps")
  const { preferences } = useWorkbenchApps()
  const selected = projects.find((item) => item.id === preferences.home)
  if (!projects.length) return <CreateHomeProject entry={entry} />
  return (
    <label
      title={selected?.label ?? t("homeProject")}
      className="relative flex h-8 min-w-0 items-center justify-center gap-1 rounded-lg text-xs text-muted-foreground hover:bg-muted focus-within:ring-2 focus-within:ring-ring max-sm:h-11"
    >
      <House
        aria-hidden
        className={cn("hidden size-4 max-sm:block", selected && "text-primary")}
      />
      <span
        className={cn("truncate max-sm:sr-only", selected && "text-primary")}
      >
        {selected?.label ?? t("chooseProject")}
      </span>
      <ChevronDown aria-hidden className="size-3.5 shrink-0" />
      <select
        title={selected?.label ?? t("homeProject")}
        className="absolute inset-0 size-full cursor-pointer opacity-0"
        value={selected?.id ?? ""}
        aria-label={entry.label + " · " + t("homeProject")}
        onChange={(event) => {
          if (event.target.value) preferences.setHome(event.target.value)
        }}
      >
        <option value="" disabled>
          {t("chooseStart")}
        </option>
        {projects.map((project) => (
          <option key={project.id} value={project.id}>
            {project.label}
          </option>
        ))}
      </select>
    </label>
  )
}

function EntryHome({ entry, projects }: Pick<RowProps, "entry" | "projects">) {
  const t = useTranslations("WorkbenchApps")
  const { preferences } = useWorkbenchApps()
  if (entry.mode === "project" && !entry.project)
    return <ProjectHome entry={entry} projects={projects} />
  const selected = preferences.home === entry.id
  const label = t(selected ? "resetHomeFor" : "homeFor", { name: entry.label })
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      aria-pressed={selected}
      title={label}
      aria-label={label}
      className={cn(
        "justify-self-center rounded-lg text-muted-foreground hover:text-primary max-sm:size-11",
        selected && "bg-primary/10 text-primary"
      )}
      onClick={() => preferences.setHome(selected ? null : entry.id)}
    >
      <House className={cn("size-4", selected && "fill-current")} />
    </Button>
  )
}

function EntryRow({ entry, projects, choice }: RowProps) {
  const t = useTranslations("WorkbenchApps")
  const { openEntry } = useWorkbenchApps()
  const detail = entry.project
    ? t("item", { name: entry.app.label })
    : t(entry.mode)
  return (
    <li
      className={cn(settingsColumns, "min-h-[60px] py-1.5 hover:bg-muted/35")}
    >
      <button
        type="button"
        className="flex min-h-11 min-w-0 items-center gap-3 rounded-lg text-left hover:text-primary focus-visible:ring-2 focus-visible:ring-ring max-sm:gap-2"
        title={entry.label + " · " + detail}
        onClick={() => void openEntry(entry)}
      >
        <EntryIcon entry={entry} />
        <span className="min-w-0">
          <span className="block truncate text-sm font-medium">
            {entry.label}
          </span>
          <span className="block truncate text-xs leading-5 text-muted-foreground">
            {detail}
          </span>
        </span>
      </button>
      <EntryPlacement entry={entry} choice={choice} />
      <EntryHome entry={entry} projects={projects} />
    </li>
  )
}

function EntryRows({ items }: { items: AppEntry[] }) {
  const { entries, preferences } = useWorkbenchApps()
  const positions = new Map(
    preferences.pins.map((pin) => [pin.id, pin.placement])
  )
  const projects = new Map<string, AppEntry[]>()
  for (const item of entries.values()) {
    if (!item.project) continue
    const parent = item.project.appId
    const list = projects.get(parent) ?? []
    list.push(item)
    projects.set(parent, list)
  }
  return (
    <ul className="divide-y divide-border/65">
      {items.map((entry) => (
        <EntryRow
          key={entry.id}
          entry={entry}
          projects={projects.get(entry.id) ?? []}
          choice={positions.get(entry.id) ?? "none"}
        />
      ))}
    </ul>
  )
}

function EntryEmpty({ emptyProjects }: { emptyProjects: boolean }) {
  const t = useTranslations("WorkbenchApps")
  const { entries, setDialog } = useWorkbenchApps()
  const allow = useBrandVisibility()("projects.add")
  return (
    <div
      role="status"
      className="flex min-h-36 flex-col items-center justify-center gap-3 p-3 text-center text-sm text-muted-foreground"
    >
      {t(
        emptyProjects
          ? "noProjectMatches"
          : entries.size
            ? "noMatches"
            : "noApps"
      )}
      {emptyProjects && allow && (
        <Button
          variant="outline"
          size="sm"
          onClick={() => setDialog({ kind: "project" })}
        >
          {t("create")}
        </Button>
      )}
    </div>
  )
}

export function EntryResults({
  resetKey,
  items,
  emptyProjects,
}: {
  resetKey: string
  items: AppEntry[]
  emptyProjects: boolean
}) {
  const t = useTranslations("WorkbenchApps")
  const { catalog } = useWorkbenchApps()
  const list = useRef<HTMLDivElement>(null)
  useEffect(() => {
    list.current?.scrollTo({ top: 0 })
  }, [resetKey])
  if (catalog.loading)
    return (
      <p role="status" className="py-8 text-center text-sm">
        {t("loading")}
      </p>
    )
  if (catalog.failed)
    return (
      <Button variant="outline" onClick={notifySkillMarketInstallationsChanged}>
        {t("failed")}
      </Button>
    )
  return (
    <div
      ref={list}
      className="min-h-0 scroll-pt-10 border-b lg:flex-1 lg:overflow-y-auto lg:overscroll-contain lg:[scrollbar-gutter:stable]"
    >
      <div
        className={cn(
          settingsColumns,
          "sticky top-0 z-10 min-h-9 border-b bg-background text-xs font-medium text-muted-foreground"
        )}
      >
        <span>{t("entryName")}</span>
        <span className="pl-2 max-sm:pl-1">{t("positions")}</span>
        <span className="text-center">{t("homeColumn")}</span>
      </div>
      <EntryRows items={items} />
      {!items.length && <EntryEmpty emptyProjects={emptyProjects} />}
    </div>
  )
}
