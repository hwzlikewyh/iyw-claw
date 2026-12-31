"use client"

import { Bot, House, MessagesSquare, SlidersHorizontal } from "lucide-react"
import { useTranslations } from "next-intl"
import type { ComponentProps } from "react"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { useSidebarContext } from "@/contexts/sidebar-context"
import { useIsMobile } from "@/hooks/use-mobile"
import { isSocialLeadsSlug } from "@/lib/plugin-panel"
import { cn } from "@/lib/utils"
import type { AppEntry } from "./entries"
import { useWorkbenchApps } from "./provider"
import { RailFooter } from "./rail-footer"
import { AddShortcut } from "./add-shortcut"
import { EntryIcon } from "./entry-icon"
import { ProjectSwitcher } from "./project-switcher"

type RailProps = ComponentProps<"button"> & { label: string; active?: boolean }

function RailButton({
  label,
  active,
  children,
  className,
  ...props
}: RailProps) {
  return (
    <button
      type="button"
      aria-current={active ? "page" : undefined}
      title={label}
      aria-label={label}
      className={cn(
        "relative flex min-h-[52px] w-full shrink-0 flex-col items-center justify-center gap-[3px] rounded-xl text-[11px] text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring aria-expanded:bg-primary/10 aria-expanded:text-primary [&>svg]:size-[21px] [&>svg]:stroke-[1.75]",
        active &&
          "bg-primary/10 font-medium text-primary before:absolute before:-left-1.5 before:h-6 before:w-[3px] before:rounded-r-full before:bg-primary",
        className
      )}
      {...props}
    >
      {children}
      <span className="w-full truncate leading-4">{label}</span>
    </button>
  )
}

function WorkDestinations() {
  const t = useTranslations("WorkbenchApps")
  const { enabled } = useBotGroups()
  const { select, section, launch, routeId } = useWorkbenchApps()
  const sidebar = useSidebarContext()
  const mobile = useIsMobile()
  const links = [
    ["work", House],
    ["bots", Bot],
    ["groups", MessagesSquare],
  ] as const
  return links.map(([name, Icon]) => {
    if (!enabled && name !== "work") return null
    const active = !launch && name === section
    return (
      <RailButton
        key={name}
        label={t(name)}
        active={active}
        onClick={() => {
          if (
            active &&
            !mobile &&
            (name !== "work" || routeId === "conversations")
          )
            sidebar.toggle()
          else select(name)
        }}
      >
        <Icon aria-hidden />
      </RailButton>
    )
  })
}

function PinnedButton({ entry }: { entry: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  const { launch, openEntry, pinned, setDialog } = useWorkbenchApps()
  const current = launch?.entry
  const parent = entry.mode === "project" && !entry.project
  const selected =
    current?.id === entry.id ||
    (current?.project?.appId === entry.id &&
      !pinned("rail").some((row) => row.id === current.id))
  const slug = entry.app.pluginSlug
  const label = entry.project
    ? entry.label
    : slug === "iyw-openfilm"
      ? t("filmShort")
      : isSocialLeadsSlug(slug)
        ? t("leadsShort")
        : entry.label
  const button = (
    <RailButton
      label={label}
      title={entry.label}
      aria-label={entry.label}
      active={selected}
      className="min-h-14"
      onContextMenu={(event) => {
        event.preventDefault()
        setDialog({ kind: "settings" })
      }}
      onClick={parent ? undefined : () => void openEntry(entry)}
    >
      <EntryIcon entry={entry} />
    </RailButton>
  )
  return parent ? (
    <ProjectSwitcher app={entry} side>
      {button}
    </ProjectSwitcher>
  ) : (
    button
  )
}

export function WorkbenchRail() {
  const t = useTranslations("WorkbenchApps")
  const { catalog, pinned, scope } = useWorkbenchApps()
  const items = pinned("rail")
  return (
    <nav
      aria-label={t("navigation")}
      className="flex h-full w-[62px] shrink-0 flex-col gap-1 overflow-y-auto border-r border-sidebar-border/80 bg-background px-1.5 py-2 select-none [scrollbar-width:none] max-[640px]:w-[52px]"
    >
      <WorkDestinations />
      {catalog.allowed && (
        <>
          <div className="mx-2.5 my-1 border-t" />
          {!!items.length && (
            <div className="min-h-14 space-y-1 overflow-y-auto overscroll-contain [scrollbar-width:none]">
              {items.map((entry) => (
                <PinnedButton key={entry.id} entry={entry} />
              ))}
            </div>
          )}
          <AddShortcut key={scope} />
        </>
      )}
      <RailFooter />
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
      {list.map((entry) => {
        const choose = entry.mode === "project" && !entry.project
        const button = (
          <button
            key={entry.id}
            type="button"
            className="flex h-9 w-full items-center gap-2 rounded-lg px-2.5 text-[13px] hover:bg-sidebar-accent"
            title={entry.label}
            onClick={choose ? undefined : () => void openEntry(entry)}
          >
            <EntryIcon compact entry={entry} />
            <span className="truncate">{entry.label}</span>
          </button>
        )
        return choose ? (
          <ProjectSwitcher side app={entry} key={entry.id}>
            {button}
          </ProjectSwitcher>
        ) : (
          button
        )
      })}
    </section>
  )
}
