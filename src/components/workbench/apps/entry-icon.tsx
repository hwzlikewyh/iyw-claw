"use client"

import { Clapperboard, FolderClosed, MessagesSquare } from "lucide-react"
import { PluginIcon } from "@/components/layout/plugin-icon"
import { isSocialLeadsSlug } from "@/lib/plugin-panel"
import { cn } from "@/lib/utils"
import type { AppEntry } from "./entries"

type IconProps = { entry: AppEntry; compact?: boolean }
function FolderMark({ entry, compact }: IconProps) {
  const slug = entry.app.pluginSlug
  const size = compact ? "size-6" : "size-[30px]"
  const film = slug === "iyw-openfilm"
  return (
    <span
      aria-hidden
      className={cn(
        size,
        "relative grid shrink-0 place-items-center rounded-[9px] bg-blue-500/10 text-blue-700 dark:text-blue-300"
      )}
    >
      <FolderClosed
        className={compact ? "size-4" : "size-5"}
        strokeWidth={1.7}
      />
      {film ? (
        <Clapperboard className="absolute -bottom-0.5 -right-0.5 size-3.5 rounded bg-blue-900/75 p-0.5 text-white" />
      ) : (
        <PluginIcon
          slug={slug}
          label={entry.app.label}
          className="absolute -right-0.5 -bottom-0.5 size-4 rounded"
        />
      )}
    </span>
  )
}

export function EntryIcon({ entry, compact }: IconProps) {
  const slug = entry.app.pluginSlug
  const size = compact ? "size-6" : "size-[30px]"
  const film = slug === "iyw-openfilm"
  const leads = isSocialLeadsSlug(slug)
  const Icon = film ? Clapperboard : MessagesSquare
  if (entry.project) return <FolderMark entry={entry} compact={compact} />
  if (!film && !leads)
    return (
      <PluginIcon
        slug={slug}
        label={entry.label}
        className={cn(size, "rounded-[9px]")}
      />
    )
  return (
    <span
      aria-hidden
      className={cn(
        size,
        "grid shrink-0 place-items-center rounded-[9px] text-white",
        film ? "bg-[#f3375b]" : "bg-[#2364e6]"
      )}
    >
      <Icon
        className={compact ? "size-[15px]" : "size-[18px]"}
        strokeWidth={1.8}
      />
    </span>
  )
}
