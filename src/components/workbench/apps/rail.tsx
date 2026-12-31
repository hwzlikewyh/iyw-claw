"use client"

import {
  Bot,
  Clapperboard,
  FolderClosed,
  House,
  MessagesSquare,
  Plus,
  Search,
  SlidersHorizontal,
} from "lucide-react"
import { useTranslations } from "next-intl"
import type { ReactNode } from "react"
import { PluginIcon } from "@/components/layout/plugin-icon"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { useSearchDialog } from "@/contexts/search-dialog-context"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { cn } from "@/lib/utils"
import type { AppEntry } from "./entries"
import { useWorkbenchApps } from "./provider"

export function EntryIcon({
  entry,
  compact,
}: {
  entry: AppEntry
  compact?: boolean
}) {
  const slug = entry.app.pluginSlug
  const size = compact ? "size-6" : "size-8"
  const Icon = entry.project
    ? FolderClosed
    : slug === "iyw-openfilm"
      ? Clapperboard
      : null
  if (!Icon)
    return <PluginIcon slug={slug} label={entry.label} className={size} />
  return (
    <span
      aria-hidden
      className={cn(
        size,
        "grid shrink-0 place-items-center rounded-[9px] bg-primary text-primary-foreground",
        slug === "iyw-openfilm" && "bg-rose-500 text-white",
        entry.project && "bg-muted text-foreground"
      )}
    >
      <Icon
        className={compact ? "size-3.5" : "size-[18px]"}
        strokeWidth={1.8}
      />
    </span>
  )
}

type RailProps = {
  label: string
  action: () => void
  active?: boolean
  children: ReactNode
}
function RailButton({ label, action, active, children }: RailProps) {
  return (
    <button
      type="button"
      aria-current={active ? "page" : undefined}
      title={label}
      onClick={action}
      className={cn(
        "relative flex min-h-14 w-full shrink-0 flex-col items-center justify-center gap-1 rounded-xl py-1.5 text-[11px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring motion-reduce:transition-none [&>svg]:size-[21px] [&>svg]:stroke-[1.7]",
        active &&
          "bg-primary/10 font-medium text-primary before:absolute before:-left-1.5 before:h-6 before:w-[3px] before:rounded-r-full before:bg-primary"
      )}
    >
      {children}
      <span className="w-full truncate leading-4">{label}</span>
    </button>
  )
}

function WorkDestinations() {
  const t = useTranslations("WorkbenchApps")
  const { enabled } = useBotGroups()
  const { select, section, launch } = useWorkbenchApps()
  return (
    <>
      <RailButton
        label={t("work")}
        active={!launch && section === "work"}
        action={() => select("work")}
      >
        <House />
      </RailButton>
      {enabled && (
        <>
          <RailButton
            label={t("bots")}
            active={!launch && section === "bots"}
            action={() => select("bots")}
          >
            <Bot />
          </RailButton>
          <RailButton
            label={t("groups")}
            active={section === "groups"}
            action={() => select("groups")}
          >
            <MessagesSquare />
          </RailButton>
        </>
      )}
    </>
  )
}

export function WorkbenchRail() {
  const t = useTranslations("WorkbenchApps")
  const { launch, setDialog, catalog, pinned, openEntry } = useWorkbenchApps()
  const { setOpen } = useSearchDialog()
  const visible = useBrandVisibility()
  const settings = () => setDialog({ kind: "settings" })
  return (
    <nav
      aria-label={t("navigation")}
      className="flex h-full w-[3.875rem] select-none shrink-0 flex-col gap-1 overflow-y-auto border-r border-sidebar-border/80 bg-background px-1.5 py-2 [scrollbar-width:none]"
    >
      <WorkDestinations />
      {catalog.allowed && (
        <>
          <div className="mx-2.5 my-1 border-t" />
          <div className="min-h-0 shrink-0 space-y-0.5">
            {pinned("rail").map((entry) => (
              <RailButton
                key={entry.id}
                label={entry.label}
                active={launch?.entry.id === entry.id}
                action={() => void openEntry(entry)}
              >
                <EntryIcon entry={entry} />
              </RailButton>
            ))}
          </div>
          <RailButton label={t("pin")} action={settings}>
            <span className="rounded-lg border border-dashed border-current/60 p-1">
              <Plus className="size-4" />
            </span>
          </RailButton>
        </>
      )}
      {visible("search") && (
        <RailButton label={t("find")} action={() => setOpen(true)}>
          <Search />
        </RailButton>
      )}
      {catalog.allowed && (
        <div className="mt-auto pt-2">
          <RailButton label={t("settings")} action={settings}>
            <SlidersHorizontal />
          </RailButton>
        </div>
      )}
    </nav>
  )
}

export function WorkspacePins() {
  const t = useTranslations("WorkbenchApps")
  const { pinned, setDialog, openEntry } = useWorkbenchApps()
  const list = pinned("workspace")
  if (!list.length) return null
  return (
    <section className="max-h-[28%] shrink-0 overflow-y-auto border-b border-sidebar-border/70 px-2 py-1.5">
      <button
        type="button"
        className="flex h-7 w-full items-center justify-between rounded-md px-2.5 text-xs font-medium text-muted-foreground hover:bg-sidebar-accent"
        title={t("manage")}
        onClick={() => setDialog({ kind: "settings" })}
      >
        {t("pinned")}
        <SlidersHorizontal className="size-3.5" />
      </button>
      {list.map((entry) => (
        <button
          key={entry.id}
          type="button"
          className="flex h-9 w-full items-center gap-2 rounded-lg px-2.5 text-[13px] hover:bg-sidebar-accent"
          title={entry.label}
          onClick={() => void openEntry(entry)}
        >
          <EntryIcon compact entry={entry} />
          <span className="truncate">{entry.label}</span>
        </button>
      ))}
    </section>
  )
}
