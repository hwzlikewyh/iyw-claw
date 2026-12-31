"use client"

import { useRef, useState } from "react"
import { Check, ChevronDown, Search, X } from "lucide-react"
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
import { useBrandVisibility } from "@/lib/brand-visibility"
import { useIywAccount } from "@/contexts/iyw-account-context"
import { cn } from "@/lib/utils"
import type { AppEntry } from "./entries"
import { HomeChoice, HomePreview } from "./home-preview"
import { useWorkbenchApps } from "./provider"
import { EntryResults } from "./shortcut-row"
import { ShortcutOrder } from "./shortcut-order"

const canStart = (entry: AppEntry) =>
  entry.mode !== "project" || !!entry.project
const filters = ["all", "plugins", "projects"] as const
type Filter = (typeof filters)[number]
const normalize = (name: string) =>
  name.trim().normalize("NFC").toLocaleLowerCase()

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

function EntryFilters({
  groups,
  filter,
  change,
}: {
  groups: Record<Filter, AppEntry[]>
  filter: Filter
  change: (value: Filter) => void
}) {
  const t = useTranslations("WorkbenchApps")
  return (
    <div
      role="group"
      aria-label={t("entryName")}
      className="flex w-fit items-center gap-1 rounded-lg bg-muted/75 p-1 max-sm:w-full"
    >
      {filters.map((id) => (
        <button
          key={id}
          type="button"
          aria-pressed={filter === id}
          onClick={() => change(id)}
          className="h-7 max-sm:min-w-0 max-sm:flex-1 rounded-md px-3 max-sm:px-1 text-[13px] whitespace-nowrap text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-pressed:bg-background aria-pressed:font-medium aria-pressed:text-foreground aria-pressed:shadow-xs max-sm:h-9"
        >
          {t(id)}{" "}
          <span className="ml-1 text-xs tabular-nums text-muted-foreground max-[380px]:hidden">
            {groups[id].length}
          </span>
        </button>
      ))}
    </div>
  )
}

function EntrySearch({
  query,
  setQuery,
}: {
  query: string
  setQuery: (value: string) => void
}) {
  const t = useTranslations("WorkbenchApps")
  const field = useRef<HTMLInputElement>(null)
  return (
    <div className="relative min-w-0 max-sm:w-full">
      <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
      <Input
        ref={field}
        type="search"
        className="h-9 w-full rounded-lg pr-9 pl-9 text-[13px] max-sm:h-11 sm:w-52 md:text-[13px] [&::-webkit-search-cancel-button]:hidden"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder={t("filter")}
        aria-label={t("filter")}
      />
      {query && (
        <Button
          variant="ghost"
          size="icon-xs"
          className="absolute top-1/2 right-1.5 -translate-y-1/2"
          aria-label={t("clearSearch")}
          onClick={() => {
            setQuery("")
            field.current?.focus()
          }}
        >
          <X />
        </Button>
      )}
    </div>
  )
}

function EntryList({ items }: { items: AppEntry[] }) {
  const t = useTranslations("WorkbenchApps")
  const [filter, change] = useState<Filter>("all")
  const [query, setQuery] = useState("")
  const search = normalize(query)
  const all = search
    ? items.filter((item) =>
        [item.label, item.app.label].some((name) =>
          normalize(name).includes(search)
        )
      )
    : items
  const groups = {
    all,
    plugins: all.filter((item) => !item.project),
    projects: all.filter((item) => item.project),
  }
  return (
    <section
      aria-label={t("entryName")}
      className="flex min-h-0 min-w-0 flex-col gap-3 px-5 pb-4 sm:px-7"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <EntryFilters groups={groups} filter={filter} change={change} />
        <EntrySearch query={query} setQuery={setQuery} />
      </div>
      <EntryResults
        resetKey={filter + ":" + search}
        items={groups[filter]}
        emptyProjects={filter === "projects" && !search}
      />
      <div className="flex flex-wrap items-center justify-between gap-2 py-1">
        <span className="text-xs text-muted-foreground">{t("help")}</span>
        <GoToMarket />
      </div>
    </section>
  )
}

function PreviewContent({ home }: { home?: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const [open, setOpen] = useState(false)
  return (
    <aside className="mx-5 min-h-0 min-w-0 rounded-lg border bg-sidebar px-3 sm:mx-7 lg:col-start-2 lg:row-span-2 lg:row-start-1 lg:mx-0 lg:overflow-y-auto lg:rounded-none lg:border-0 lg:border-l lg:px-5 lg:py-5">
      <button
        type="button"
        aria-controls="workbench-preview"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="flex min-h-11 w-full items-center justify-between gap-2 text-sm font-medium lg:hidden"
      >
        {t("previewAndOrder")}
        <ChevronDown className={cn("size-4", open && "rotate-180")} />
      </button>
      <div
        id="workbench-preview"
        className={cn("space-y-5 max-lg:pb-4", !open && "max-lg:hidden")}
      >
        <HomePreview home={home} />
        <ShortcutOrder />
      </div>
    </aside>
  )
}

function WorkspaceHeading() {
  const org = useIywAccount().profile?.org_name
  const t = useTranslations("WorkbenchApps")
  const { preferences } = useWorkbenchApps()
  return (
    <DialogHeader className="flex flex-wrap items-center justify-between gap-x-4 border-b px-5 py-4 sm:px-7">
      <DialogTitle className="text-xl font-semibold">
        {t("customize")}
      </DialogTitle>
      <DialogDescription
        className="mr-3 flex items-center gap-1.5 text-xs"
        role="status"
      >
        {org && (
          <span className="mr-2 hidden max-w-40 truncate sm:block" title={org}>
            {org}
          </span>
        )}
        {!preferences.temporary && <Check className="size-3.5 shrink-0" />}
        {t(preferences.temporary ? "temporary" : "saved")}
      </DialogDescription>
    </DialogHeader>
  )
}

export function EntrySettings() {
  const { entries, preferences, setDialog } = useWorkbenchApps()
  const allowCreate = useBrandVisibility()("projects.add")
  const items = [...entries.values()].filter(
    (item) => allowCreate || canStart(item)
  )
  const choices = items.filter(canStart)
  const home = choices.find((item) => item.id === preferences.home)
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) setDialog(null)
      }}
    >
      <DialogContent className="max-w-[1080px] grid-rows-[auto_minmax(0,1fr)] gap-0 overflow-hidden rounded-2xl p-0 lg:h-[min(800px,90dvh)]">
        <WorkspaceHeading />
        <div className="grid min-h-0 min-w-0 grid-cols-1 content-start gap-y-5 overflow-y-auto overscroll-contain lg:grid-cols-[minmax(0,1fr)_21.5rem] lg:grid-rows-[auto_minmax(15rem,1fr)]">
          <div className="min-w-0 px-5 pt-5 sm:px-7">
            <HomeChoice home={home} items={choices} />
          </div>
          <PreviewContent home={home} />
          <EntryList items={items} />
        </div>
      </DialogContent>
    </Dialog>
  )
}
