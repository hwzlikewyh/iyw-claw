"use client"

import { useState } from "react"
import { ArrowUp, House, Plus, Search } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { HomeChoice, HomePreview } from "./home-preview"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { notifySkillMarketInstallationsChanged } from "@/lib/skill-market-installation-events"
import { cn } from "@/lib/utils"
import type { AppEntry, Placement } from "./entries"
import { EntryIcon } from "./rail"
import { useWorkbenchApps } from "./provider"

const selectStyle =
  "min-w-0 truncate rounded-lg border bg-background px-2 py-2 text-xs outline-none focus-visible:ring-2 focus-visible:ring-ring"
const canStart = (entry: AppEntry) =>
  entry.mode !== "project" || !!entry.project
const placements = ["rail", "workspace", "none"] as const

function EntryRow({ entry }: { entry: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { openEntry } = useWorkbenchApps()
  const { label } = entry
  return (
    <div className="flex flex-wrap items-center gap-2 py-3 sm:flex-nowrap">
      <button
        type="button"
        title={label}
        onClick={() => void openEntry(entry)}
        className="flex min-w-28 flex-1 items-center gap-2.5 rounded-md text-left hover:text-primary"
      >
        <EntryIcon entry={entry} />
        <span className="min-w-0">
          <span className="block truncate text-[13px] font-medium">
            {label}
          </span>
          <span className="block truncate text-xs text-muted-foreground">
            {entry.project
              ? t("item", { name: entry.app.label })
              : t(entry.mode)}
          </span>
        </span>
      </button>
      <EntryPlacement entry={entry} />
      <EntryHome entry={entry} />
    </div>
  )
}

function EntryPlacement({ entry }: { entry: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { pinned, preferences: prefs } = useWorkbenchApps()
  const { id, label } = entry
  const place = prefs.pins.find((pin) => pin.id === id)?.placement ?? "none"
  const options = placements.filter((mode) => !entry.project || mode !== "rail")
  const peers = pinned(place)
  const previous = peers[peers.findIndex((item) => item.id === id) - 1]

  return (
    <>
      {" "}
      {previous && (
        <Button
          size="icon-xs"
          variant="ghost"
          aria-label={t("up", { name: label })}
          onClick={() => prefs.moveBefore(id, previous.id)}
        >
          <ArrowUp />
        </Button>
      )}
      <select
        className={selectStyle}
        aria-label={t("where", { name: label })}
        value={place}
        onChange={(e) => prefs.place(id, e.target.value as Placement)}
      >
        {options.map((mode) => (
          <option key={mode} value={mode}>
            {t(mode === "workspace" ? "pinned" : mode)}
          </option>
        ))}
      </select>
    </>
  )
}

function EntryHome({ entry }: { entry: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { openEntry, preferences: prefs } = useWorkbenchApps()
  const { id } = entry
  const selected = prefs.home === id
  return canStart(entry) ? (
    <Button
      variant={selected ? "secondary" : "ghost"}
      size="sm"
      className={cn(
        "min-w-20 text-xs",
        selected && "bg-primary/10 text-primary"
      )}
      aria-pressed={selected}
      title={selected ? t("noHome") : t("home")}
      onClick={() => prefs.setHome(selected ? null : id)}
    >
      <House className="size-3.5" />
      {t(selected ? "isHome" : "home")}
    </Button>
  ) : (
    <Button
      size="sm"
      variant="ghost"
      title={t("homeProject")}
      className="min-w-20 text-xs"
      onClick={() => void openEntry(entry)}
    >
      <Plus />
      {t("create")}
    </Button>
  )
}

export function GoToMarket() {
  const t = useTranslations("WorkbenchApps")
  const { setDialog } = useWorkbenchApps()
  const { openPluginMarket } = useWorkbenchRoute()
  return (
    <Button
      variant="outline"
      size="sm"
      onClick={() => {
        setDialog(null)
        openPluginMarket()
      }}
    >
      {t("market")}
    </Button>
  )
}

function EntryList({ items }: { items: AppEntry[] }) {
  const t = useTranslations("WorkbenchApps")
  const { catalog } = useWorkbenchApps()
  const [query, setQuery] = useState("")
  const matches = items.filter((entry) =>
    [entry.label, entry.app.label].some((label) =>
      label.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())
    )
  )
  if (catalog.loading) return <p role="status">{t("loading")}</p>
  if (catalog.failed)
    return (
      <Button variant="outline" onClick={notifySkillMarketInstallationsChanged}>
        {t("failed")}
      </Button>
    )
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-base font-semibold">{t("positions")}</h3>
        <label className="relative min-w-28">
          <Search className="absolute top-2.5 left-3 size-3.5 text-muted-foreground" />
          <Input
            type="search"
            className="h-9 pl-9 text-xs"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("filter")}
            aria-label={t("filter")}
          />
        </label>
      </div>
      <p className="text-xs text-muted-foreground">{t("help")}</p>
      <div className="divide-y border-y">
        {matches.map((entry) => (
          <EntryRow key={entry.id} entry={entry} />
        ))}
      </div>
      {!matches.length && (
        <p className="py-5 text-center text-sm text-muted-foreground">
          {t(items.length ? "noMatches" : "noApps")}
        </p>
      )}
      <GoToMarket />
    </div>
  )
}

export function EntrySettings() {
  const t = useTranslations("WorkbenchApps")
  const { entries, preferences, setDialog, pinned } = useWorkbenchApps()
  const allowCreate = useBrandVisibility()("projects.add")
  const items = [
    ...new Set([
      ...pinned("rail"),
      ...pinned("workspace"),
      ...entries.values(),
    ]),
  ].filter((e) => allowCreate || canStart(e))
  const home = items.find(
    (item) => item.id === preferences.home && canStart(item)
  )
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) setDialog(null)
      }}
    >
      <DialogContent className="max-h-[90dvh] max-w-5xl overflow-y-auto rounded-2xl sm:p-7">
        <DialogHeader>
          <DialogTitle className="text-xl">{t("customize")}</DialogTitle>
          <DialogDescription>
            {t(preferences.temporary ? "temporary" : "saved")}
          </DialogDescription>
        </DialogHeader>
        <div className="grid min-h-0 gap-7 overflow-y-auto px-0.5 pb-1 lg:grid-cols-[1fr_18rem]">
          <section className="min-w-0 space-y-5">
            <HomeChoice home={home} items={items.filter(canStart)} />
            <EntryList items={items} />
          </section>
          <HomePreview home={home} />
        </div>
      </DialogContent>
    </Dialog>
  )
}
