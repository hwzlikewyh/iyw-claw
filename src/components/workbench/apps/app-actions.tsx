"use client"

import {
  ChevronDown,
  ChevronUp,
  FileText,
  FolderClosed,
  FolderPlus,
  LogOut,
  MessageSquareText,
  MessagesSquare,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { Button } from "@/components/ui/button"
import { cn } from "@/lib/utils"
import { useWorkbenchApps } from "./provider"
import { useAppProjects } from "./open-projects"
import { ProjectSwitcher } from "./project-switcher"
import { EntryIcon } from "./entry-icon"
import { ActivityMark } from "./activity-mark"
import {
  useAssistantSummary,
  useGroupStatus,
  useLinkedGroup,
  type Activity,
} from "./task-status"
import type { AppEntry } from "./entries"

const background: Record<Activity, string> = {
  idle: "",
  completed: "",
  stopped: "",
  running: "bg-blue-500/10 text-blue-700 dark:text-blue-300",
  waiting: "bg-amber-500/15 text-amber-800 dark:text-amber-300",
  failed: "bg-red-500/10 text-red-700 dark:text-red-300",
}

type StatusProps = { kind: "assistant" | "group"; status: Activity }
function StatusButton({ kind, status }: StatusProps) {
  const { dock, setDock } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  const Icon = kind === "assistant" ? MessageSquareText : MessagesSquare
  const shown = dock?.kind === kind
  const label = t(kind)
  const info =
    status === "idle"
      ? label
      : label + " · " + t(status === "failed" ? "failedTask" : status)
  const title = t(shown ? "hideDock" : "showDock", { name: info })
  return (
    <button
      type="button"
      title={title}
      aria-label={title}
      data-dock-trigger={kind}
      aria-expanded={shown}
      aria-controls="workbench-dock"
      className={cn(
        "flex h-[30px] shrink-0 items-center gap-1.5 rounded-lg px-[9px] text-[13px] font-medium hover:ring-1 hover:ring-inset hover:ring-border focus-visible:ring-2 focus-visible:ring-ring max-[830px]:px-[5px] max-[610px]:gap-1 max-[610px]:px-1 max-[610px]:text-xs max-[380px]:text-[11px]",
        shown && "bg-primary/10 text-primary",
        background[status]
      )}
      onClick={() =>
        setDock((current) =>
          current?.kind === kind ? null : { kind, wide: current?.wide ?? false }
        )
      }
    >
      <Icon className="size-4 stroke-[1.7] max-[610px]:hidden" aria-hidden />
      <span className="max-[350px]:max-w-10 max-[350px]:truncate">{label}</span>
      {status !== "idle" && (
        <span
          role="status"
          className="inline-flex items-center before:mr-1.5 before:h-3 before:border-l before:border-current/25 max-[610px]:before:hidden"
        >
          <ActivityMark status={status} compact />
        </span>
      )}
      {shown && (
        <ChevronUp className="size-3.5 max-[830px]:hidden" aria-hidden />
      )}
    </button>
  )
}

function DockButtons({ tabId, entry }: { tabId: string; entry: AppEntry }) {
  const { enabled } = useBotGroups()
  const assistant = useAssistantSummary(tabId)
  const group = useGroupStatus(useLinkedGroup(entry.id))
  return (
    <>
      {enabled && <StatusButton kind="group" status={group} />}
      <StatusButton kind="assistant" status={assistant} />
    </>
  )
}

function ProjectTitle({ app, entry }: { app: AppEntry; entry: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const apps = useWorkbenchApps()
  const { opened } = useAppProjects(app, apps)
  const title = t("switchProject", { name: entry.label })
  return (
    <>
      <span
        className="ml-1 text-muted-foreground/60 max-[830px]:hidden"
        aria-hidden
      >
        /
      </span>
      <ProjectSwitcher app={app}>
        <button
          type="button"
          title={title}
          aria-label={title}
          className="group/project flex min-w-0 items-center gap-3 rounded-lg text-[13px] focus-visible:ring-2 focus-visible:ring-ring"
        >
          <span className="flex h-8 min-w-0 max-w-[min(34vw,360px)] items-center gap-2 rounded-lg px-2.5 hover:bg-accent group-aria-expanded/project:bg-accent max-[1040px]:max-w-[25vw] max-sm:gap-1 max-sm:px-1">
            <FolderClosed className="size-[15px] shrink-0 text-muted-foreground max-[830px]:hidden" />
            <span className="truncate">{entry.label}</span>
            <ChevronDown className="size-3.5 shrink-0 text-muted-foreground" />
          </span>
          {opened.size > 1 && (
            <span className="shrink-0 rounded-md bg-muted px-2 py-1 text-xs text-muted-foreground max-[1040px]:hidden">
              {t("openCount", { count: opened.size })}
            </span>
          )}
        </button>
      </ProjectSwitcher>
    </>
  )
}

function ProjectActions({ entry, app }: { entry: AppEntry; app: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { setDialog } = useWorkbenchApps()
  const visible = useBrandVisibility()
  return (
    <div className="mr-1 flex shrink-0 items-center gap-0.5 text-muted-foreground after:mx-1.5 after:h-5 after:border-r max-[830px]:hidden [&>button]:rounded-lg">
      <Button
        variant="ghost"
        size="icon-sm"
        title={t("notes")}
        aria-label={t("notes")}
        className="max-[1040px]:hidden"
        onClick={() => setDialog({ kind: "notes", id: entry.id })}
      >
        <FileText />
      </Button>
      {visible("projects.add") && (
        <Button
          variant="ghost"
          size="icon-sm"
          title={t("projectTitle")}
          aria-label={t("projectTitle")}
          onClick={() => setDialog({ kind: "project", id: app.id })}
        >
          <FolderPlus />
        </Button>
      )}
      <Button
        variant="ghost"
        size="icon-sm"
        title={t("exitCurrent")}
        aria-label={t("exitCurrent")}
        onClick={() => setDialog({ kind: "exit", id: entry.id })}
      >
        <LogOut />
      </Button>
    </div>
  )
}

export function AppActions() {
  const { launch, entries, setTools } = useWorkbenchApps()
  if (!launch) return null
  const { entry, tabId } = launch
  const app = entry.project && entries.get(entry.project.appId)
  const brand = app ?? entry
  return (
    <header className="pointer-events-auto flex h-[46px] min-w-0 shrink-0 items-center gap-1.5 border-b bg-background px-3.5 max-[610px]:gap-0.5 max-[610px]:px-1.5">
      <div className="mr-auto flex min-w-0 items-center gap-2 max-[610px]:gap-0.5">
        <span
          title={brand.label}
          className={cn(
            "flex min-w-0 items-center gap-2 text-sm font-semibold",
            app && "shrink-0 max-[335px]:hidden"
          )}
        >
          <EntryIcon compact entry={brand} />
          <span
            className={cn(
              "max-w-[23vw] truncate",
              app && "max-[1040px]:max-w-[125px] max-[830px]:sr-only"
            )}
          >
            {brand.label}
          </span>
        </span>
        {app && <ProjectTitle app={app} entry={entry} />}
      </div>
      {app && <ProjectActions app={app} entry={entry} />}
      <div className="shrink-0" ref={setTools} />
      {entry.mode !== "page" && <DockButtons tabId={tabId} entry={entry} />}
    </header>
  )
}
