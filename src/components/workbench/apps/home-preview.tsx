"use client"

import {
  ArrowUpRight,
  Bot,
  ChevronDown,
  House,
  MessagesSquare,
  Plus,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { prefersPluginWindow } from "@/lib/plugin-panel-window"
import { cn } from "@/lib/utils"
import type { AppEntry } from "./entries"
import { EntryIcon } from "./entry-icon"
import { useWorkbenchApps } from "./provider"

const RAIL_LIMIT = 3
const LIST_LIMIT = 3

function MiniRail({ home }: { home?: AppEntry }) {
  const { enabled } = useBotGroups()
  const { pinned } = useWorkbenchApps()
  const rail = pinned("rail")
  const active = rail.some((item) => item.id === home?.id)
    ? home?.id
    : home?.project?.appId
  return (
    <div className="flex w-9 shrink-0 flex-col items-center gap-2 border-r bg-background py-3 text-muted-foreground [&>svg]:size-3.5">
      <House className={home ? undefined : "text-primary"} />
      {enabled && (
        <>
          <Bot />
          <MessagesSquare />
        </>
      )}
      {rail.length > 0 && <div className="w-4 border-t" />}
      {rail.slice(0, RAIL_LIMIT).map((entry) => (
        <div
          key={entry.id}
          className={cn(
            "grid size-4 place-content-center rounded-[5px] [&>*]:scale-[0.67]",
            entry.id === active &&
              "ring-2 ring-primary/40 ring-offset-1 ring-offset-background"
          )}
        >
          <EntryIcon entry={entry} compact />
        </div>
      ))}
      {rail.length > RAIL_LIMIT ? (
        <span className="text-[11px] leading-none">
          +{rail.length - RAIL_LIMIT}
        </span>
      ) : (
        <Plus />
      )}
    </div>
  )
}

function MiniList() {
  const t = useTranslations("WorkbenchApps")
  const { pinned } = useWorkbenchApps()
  const items = pinned("workspace")
  return (
    <div className="flex min-w-0 w-[33%] shrink-0 flex-col gap-2 border-r bg-sidebar p-2.5 text-[11px] text-muted-foreground">
      <strong className="truncate font-medium text-foreground">
        {t("work")}
      </strong>
      <div className="h-2.5 w-4/5 rounded bg-primary/15" />
      <div className="h-1 w-2/3 rounded bg-muted-foreground/15" />
      {!!items.length && <span className="mt-1 truncate">{t("pinned")}</span>}
      {items.slice(0, LIST_LIMIT).map((item) => (
        <span key={item.id} className="truncate text-foreground/80">
          {item.label}
        </span>
      ))}
      {items.length > LIST_LIMIT && <span>+{items.length - LIST_LIMIT}</span>}
    </div>
  )
}

function PreviewWindow({ home }: { home?: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const label = home?.label ?? t("workspace")
  const subtitle = home?.project ? home.app.label : home && t(home.mode)
  const separate = home && prefersPluginWindow(home.app)
  return (
    <div className="overflow-hidden rounded-xl border bg-background">
      <div
        aria-hidden
        className="flex h-6 items-center gap-1 border-b bg-muted/45 px-2.5 [&>span]:size-1.5 [&>span]:rounded-full [&>span]:bg-muted-foreground/30"
      >
        <span />
        <span />
        <span />
      </div>
      <div className="flex min-h-48">
        <div aria-hidden className="contents">
          {!separate && <MiniRail home={home} />}
          {!home && <MiniList />}
        </div>
        <div className="flex min-w-0 flex-1 flex-col items-center justify-center gap-2 px-3 text-center">
          {home ? (
            <EntryIcon entry={home} />
          ) : (
            <House className="size-6 text-primary" />
          )}
          <strong
            className="max-w-full truncate text-[13px] font-semibold"
            title={label}
          >
            {label}
          </strong>
          {subtitle && (
            <span className="max-w-full truncate text-xs text-muted-foreground">
              {subtitle}
            </span>
          )}
        </div>
      </div>
    </div>
  )
}

export function HomePreview({ home }: { home?: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { openEntry, setDialog, select, catalog } = useWorkbenchApps()
  function open() {
    if (home) return void openEntry(home)
    setDialog(null)
    select("work")
  }
  return (
    <section className="space-y-3">
      <div className="flex items-center justify-between gap-2">
        <h3 className="text-sm font-semibold">{t("preview")}</h3>
        <Button
          size="sm"
          variant="ghost"
          disabled={catalog.loading || catalog.failed}
          onClick={open}
          className="h-7 gap-1 rounded-lg px-2 text-xs text-primary hover:bg-primary/10 hover:text-primary"
        >
          {t("openNow")}
          <ArrowUpRight />
        </Button>
      </div>
      <PreviewWindow home={home} />
    </section>
  )
}

function HomeOptions({ items }: { items: AppEntry[] }) {
  const t = useTranslations("WorkbenchApps")
  const plugins = items.filter((entry) => !entry.project)
  const projects = items.filter((entry) => entry.project)
  return (
    <>
      <option value="">{t("workspace")}</option>
      {!!plugins.length && (
        <optgroup label={t("plugins")}>
          {plugins.map((entry) => (
            <option key={entry.id} value={entry.id}>
              {entry.label}
            </option>
          ))}
        </optgroup>
      )}
      {!!projects.length && (
        <optgroup label={t("projects")}>
          {projects.map((entry) => (
            <option key={entry.id} value={entry.id}>
              {entry.label} · {entry.app.label}
            </option>
          ))}
        </optgroup>
      )}
    </>
  )
}

function MissingHome() {
  const t = useTranslations("WorkbenchApps")
  const { preferences } = useWorkbenchApps()
  return (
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
  )
}

function homeLabel(entry: AppEntry) {
  return entry.project ? entry.label + " · " + entry.app.label : entry.label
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
  const unavailable = catalog.loading || catalog.failed
  return (
    <section className="space-y-2">
      <label className="flex flex-wrap items-center justify-between gap-3 text-sm font-semibold">
        <span>{t("startup")}</span>
        <span className="relative flex h-10 min-w-0 w-full items-center gap-2 rounded-lg border bg-background px-3 text-[13px] font-normal hover:border-muted-foreground/50 focus-within:ring-2 focus-within:ring-ring sm:w-3/5">
          {home ? (
            <EntryIcon compact entry={home} />
          ) : (
            <House aria-hidden className="size-4 shrink-0 text-primary" />
          )}
          <span className="min-w-0 flex-1 truncate">
            {unavailable
              ? t(catalog.failed ? "unavailable" : "loading")
              : home
                ? homeLabel(home)
                : t("workspace")}
          </span>
          <ChevronDown aria-hidden className="size-4 text-muted-foreground" />
          <select
            value={home?.id ?? ""}
            className="absolute inset-0 size-full cursor-pointer opacity-0 disabled:cursor-default"
            disabled={unavailable}
            aria-label={t("chooseStart")}
            title={home ? homeLabel(home) : t("workspace")}
            onChange={(event) =>
              preferences.setHome(event.target.value || null)
            }
          >
            <HomeOptions items={items} />
          </select>
        </span>
      </label>
      {!unavailable && !home && preferences.home && <MissingHome />}
    </section>
  )
}
