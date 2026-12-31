"use client"

import { useState, type ReactElement } from "react"
import {
  Check,
  ChevronRight,
  Folder,
  LayoutGrid,
  LogOut,
  Plus,
  X,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import type { AppEntry } from "./entries"
import { EntryIcon } from "./entry-icon"
import { ActivityMark } from "./activity-mark"
import { useWorkbenchApps } from "./provider"
import { useAppProjects } from "./open-projects"
import {
  projectActivity,
  useAssistantSummary,
  useGroupStatus,
  useLinkedGroup,
} from "./task-status"

const SEARCH_THRESHOLD = 6
type ListProps = { app: AppEntry; close: () => void; all?: boolean }

function ProjectStatus({ id, tabId }: { id: string; tabId: string }) {
  const t = useTranslations("WorkbenchApps")
  const assistant = useAssistantSummary(tabId)
  const group = useGroupStatus(useLinkedGroup(id))
  const status = projectActivity(assistant, group)
  return status === "idle" ? (
    <span className="text-xs text-muted-foreground">{t("opened")}</span>
  ) : (
    <ActivityMark status={status} />
  )
}

type RowProps = { entry: AppEntry; tabId?: string; close: () => void }
function ProjectRow({ entry, tabId, close }: RowProps) {
  const t = useTranslations("WorkbenchApps")
  const { launch, openEntry, setDialog } = useWorkbenchApps()
  const active = launch?.entry.id === entry.id
  const Icon = active ? Check : Folder
  const exit = t("exitNamed", { name: entry.label })
  return (
    <div
      data-active={active}
      className="flex min-w-0 items-center rounded-lg hover:bg-accent data-[active=true]:bg-primary/10 data-[active=true]:text-primary"
    >
      <button
        type="button"
        title={entry.label}
        aria-current={active ? "page" : undefined}
        className="flex h-10 min-w-0 flex-1 items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
        onClick={() => {
          close()
          void openEntry(entry)
        }}
      >
        <Icon className="size-4 shrink-0" aria-hidden />
        <span className="flex-1 truncate">{entry.label}</span>
        {tabId ? (
          <ProjectStatus id={entry.id} tabId={tabId} />
        ) : (
          <ChevronRight className="size-3.5 shrink-0 text-muted-foreground" />
        )}
      </button>
      {tabId && !active && (
        <Button
          variant="ghost"
          size="icon-xs"
          title={exit}
          aria-label={exit}
          className="mr-1 rounded-md text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
          onClick={() => {
            close()
            setDialog({ kind: "exit", id: entry.id })
          }}
        >
          <X />
        </Button>
      )}
    </div>
  )
}

function ProjectFilter({
  search,
  change,
}: {
  search: string
  change: (s: string) => void
}) {
  const t = useTranslations("WorkbenchApps")
  return (
    <input
      type="search"
      value={search}
      onChange={(event) => change(event.target.value)}
      placeholder={t("projectSearch")}
      aria-label={t("projectSearch")}
      className="mt-2 h-9 shrink-0 rounded-lg border bg-transparent px-3 text-[13px] outline-none focus:border-primary"
    />
  )
}

function ProjectRows({ app, close, all }: ListProps) {
  const t = useTranslations("WorkbenchApps")
  const apps = useWorkbenchApps()
  const { projects, opened } = useAppProjects(app, apps)
  const [search, setSearch] = useState("")
  const query = search.trim().normalize("NFC").toLowerCase()
  const matches = projects.filter((entry) =>
    entry.label.normalize("NFC").toLowerCase().includes(query)
  )
  return (
    <>
      {(all || projects.length > SEARCH_THRESHOLD || search) && (
        <ProjectFilter search={search} change={setSearch} />
      )}
      <div className="min-h-0 overflow-y-auto overscroll-contain py-2">
        {[true, false].map((open) => {
          const rows = matches.filter((entry) => opened.has(entry.id) === open)
          return rows.length ? (
            <section key={String(open)}>
              <h3 className="px-2 pb-1 pt-2 text-xs text-muted-foreground">
                {t(open ? "opened" : "recent")}
              </h3>
              {rows.map((entry) => (
                <ProjectRow
                  key={entry.id}
                  entry={entry}
                  tabId={opened.get(entry.id)?.id}
                  close={close}
                />
              ))}
            </section>
          ) : null
        })}
        {!matches.length && (
          <p
            role="status"
            className="p-4 text-center text-[13px] text-muted-foreground"
          >
            {t(projects.length ? "noMatches" : "noProjects")}
          </p>
        )}
      </div>
    </>
  )
}

function ProjectFooter({ app, close }: ListProps) {
  const t = useTranslations("WorkbenchApps")
  const { launch, setDialog } = useWorkbenchApps()
  const entry = launch?.entry
  return (
    <div className="flex shrink-0 items-center justify-between border-t pt-2 [&>button]:rounded-lg">
      <Button
        variant="ghost"
        size="sm"
        onClick={() => {
          close()
          setDialog({ kind: "choose", id: app.id })
        }}
      >
        <LayoutGrid />
        {t("allProjects")}
      </Button>
      {entry?.project?.appId === app.id && (
        <Button
          variant="ghost"
          size="sm"
          onClick={() => {
            close()
            setDialog({ kind: "exit", id: entry.id })
          }}
        >
          <LogOut />
          {t("exitCurrent")}
        </Button>
      )}
    </div>
  )
}

function ProjectMenu({ app, close, all }: ListProps) {
  const t = useTranslations("WorkbenchApps")
  const visible = useBrandVisibility()
  const { setDialog } = useWorkbenchApps()
  return (
    <>
      <div className="flex shrink-0 items-center gap-2 border-b px-1.5 pb-2.5">
        <EntryIcon entry={app} compact />
        <strong className="min-w-0 flex-1 truncate text-sm font-semibold">
          {app.label}
        </strong>
        {visible("projects.add") && (
          <Button
            variant="ghost"
            size="sm"
            className="rounded-lg bg-primary/5 text-primary hover:bg-primary/10 hover:text-primary"
            onClick={() => {
              close()
              setDialog({ kind: "project", id: app.id })
            }}
          >
            <Plus />
            {t("newProjectShort")}
          </Button>
        )}
      </div>
      <ProjectRows app={app} all={all} close={close} />
      {!all && <ProjectFooter app={app} close={close} />}
    </>
  )
}

export function ProjectSwitcher({
  app,
  side,
  children,
}: {
  app: AppEntry
  side?: boolean
  children: ReactElement
}) {
  const [open, setOpen] = useState(false)
  const { setDock } = useWorkbenchApps()
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        if (next) setDock((dock) => (dock?.wide ? dock : null))
        setOpen(next)
      }}
    >
      <PopoverTrigger asChild>{children}</PopoverTrigger>
      <PopoverContent
        side={side ? "right" : "bottom"}
        align="start"
        sideOffset={side ? 12 : 7}
        collisionPadding={8}
        aria-label={app.label}
        className="max-h-[min(70dvh,var(--radix-popover-content-available-height))] w-[min(346px,calc(100vw-16px))] gap-0 rounded-[14px] border p-2.5 shadow-xl"
      >
        <ProjectMenu app={app} close={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  )
}

export function ProjectChooser({ app }: { app: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { setDialog } = useWorkbenchApps()
  const close = () => setDialog(null)
  return (
    <Dialog open onOpenChange={close}>
      <DialogContent className="flex max-h-[80dvh] flex-col gap-0 rounded-[18px] p-5">
        <DialogTitle className="mb-4">{t("allProjects")}</DialogTitle>
        <DialogDescription className="sr-only">{app.label}</DialogDescription>
        <ProjectMenu app={app} close={close} all />
      </DialogContent>
    </Dialog>
  )
}
