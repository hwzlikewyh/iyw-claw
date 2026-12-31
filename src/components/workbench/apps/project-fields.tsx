"use client"

import { useId, useState } from "react"
import { Check, ChevronDown, ChevronsUpDown, FolderOpen } from "lucide-react"
import { useTranslations } from "next-intl"
import { Input } from "@/components/ui/input"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { joinFsPath } from "@/lib/path-utils"
import { cn } from "@/lib/utils"
import type { AppEntry } from "./entries"
import { EntryIcon } from "./entry-icon"
import { useWorkbenchApps } from "./provider"
import { validProjectName, MAX_LENGTH } from "./project"

const SEARCH_THRESHOLD = 4
const field =
  "flex min-w-0 w-full items-center gap-2.5 rounded-[9px] border border-input bg-background px-3 text-left text-[13px] outline-none hover:bg-accent/50 focus-visible:ring-2 focus-visible:ring-ring/40"

function Creator({ entry }: { entry: AppEntry }) {
  const t = useTranslations("WorkbenchApps")
  return (
    <>
      <EntryIcon entry={entry} />
      <span className="truncate font-medium">{entry.label}</span>
      <span className="truncate text-xs text-muted-foreground max-sm:hidden">
        {t(entry.app.pluginSlug === "iyw-openfilm" ? "film" : "projectHint")}
      </span>
    </>
  )
}

type CreatorProps = { entry: AppEntry; select: (id: string) => void }
function CreatorChoices({ entry, select }: CreatorProps) {
  const t = useTranslations("WorkbenchApps")
  const { catalog } = useWorkbenchApps()
  const [query, setQuery] = useState("")
  const creators = catalog.apps.filter((app) => app.mode === "project")
  const choices = creators.filter((app) =>
    app.label.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())
  )
  return (
    <>
      {creators.length > SEARCH_THRESHOLD && (
        <Input
          type="search"
          placeholder={t("pluginSearch")}
          aria-label={t("pluginSearch")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      )}
      {choices.map((app) => (
        <button
          type="button"
          key={app.id}
          aria-pressed={entry.id === app.id}
          className={cn(
            field,
            "min-h-12 border-0 aria-pressed:bg-primary/10 aria-pressed:text-primary"
          )}
          onClick={() => {
            select(app.id)
          }}
        >
          <Creator entry={app} />
          {entry.id === app.id && <Check className="ml-auto size-4 shrink-0" />}
        </button>
      ))}
      {!choices.length && (
        <p role="status" className="px-2 py-3 text-xs text-muted-foreground">
          {t("noMatches")}
        </p>
      )}
    </>
  )
}

export function Creators({ entry, select }: CreatorProps) {
  const t = useTranslations("WorkbenchApps")
  const [open, setOpen] = useState(false)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button
          type="button"
          className={cn(field, "h-[53px]")}
          aria-label={t("pickCreator", { name: entry.label })}
        >
          <Creator entry={entry} />
          <ChevronsUpDown className="ml-auto size-4 shrink-0 text-muted-foreground" />
        </button>
      </PopoverTrigger>
      <PopoverContent
        align="start"
        className="max-h-[min(35vh,225px)] w-[var(--radix-popover-trigger-width)] gap-0.5 overflow-y-auto rounded-xl border p-1.5 shadow-lg"
        aria-label={t("createWith")}
      >
        <CreatorChoices
          entry={entry}
          select={(id) => {
            select(id)
            setOpen(false)
          }}
        />
      </PopoverContent>
    </Popover>
  )
}

type Fields = {
  name: string
  setName: (value: string) => void
  existing?: AppEntry
  parent: string
  pick: () => void
}

function LocationField({
  id,
  parent,
  pick,
}: Pick<Fields, "parent" | "pick"> & { id: string }) {
  const t = useTranslations("WorkbenchApps")
  return (
    <>
      <label htmlFor={id + "-dir"}>{t("location")}</label>
      <button
        type="button"
        id={id + "-dir"}
        title={parent || t("pick")}
        className={cn(field, "h-[41px]")}
        onClick={pick}
      >
        <FolderOpen className="size-[17px] shrink-0 text-muted-foreground" />
        <span className="min-w-0 flex-1 truncate">{parent || t("pick")}</span>
        <ChevronDown className="size-3.5 shrink-0 text-muted-foreground" />
      </button>
    </>
  )
}

export function ProjectFields({
  name,
  setName,
  existing,
  parent,
  pick,
}: Fields) {
  const t = useTranslations("WorkbenchApps")
  const id = useId()
  const trimmed = name.trim()
  const invalid = !!trimmed && !existing && !validProjectName(trimmed)
  const path = parent && trimmed && !invalid ? joinFsPath(parent, trimmed) : ""
  const hint = existing
    ? t("same")
    : invalid
      ? t("badName")
      : path
        ? t("createAt", { path })
        : t("pickHint")
  return (
    <>
      <label htmlFor={id}>{t("name")}</label>
      <Input
        id={id}
        autoFocus
        required
        maxLength={MAX_LENGTH}
        value={name}
        onChange={(e) => setName(e.target.value)}
        placeholder={t("placeholder")}
        aria-describedby={id + "-hint"}
        aria-invalid={invalid}
        className="h-[41px] rounded-[9px] px-3 text-[13px]"
      />
      {!existing && <LocationField id={id} parent={parent} pick={pick} />}
      <p
        role="status"
        id={id + "-hint"}
        title={hint}
        className={cn(
          "-mt-1.5 break-all text-xs leading-[18px] text-muted-foreground sm:col-start-2 sm:-mt-2",
          invalid && "text-destructive"
        )}
      >
        {hint}
      </p>
    </>
  )
}
