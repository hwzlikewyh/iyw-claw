"use client"

import { Check, FolderOpen } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { cn } from "@/lib/utils"
import type { AppEntry } from "./entries"
import { EntryIcon } from "./rail"
import { useWorkbenchApps } from "./provider"

function Creator({
  entry,
  active,
  choose,
}: {
  entry: AppEntry
  active: boolean
  choose: () => void
}) {
  const t = useTranslations("WorkbenchApps")
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={choose}
      className={cn(
        "relative flex min-w-0 items-center gap-3 rounded-xl border p-3.5 text-left hover:bg-accent/60",
        active && "border-primary bg-primary/[0.04] ring-1 ring-primary"
      )}
    >
      <EntryIcon entry={entry} />
      <span className="min-w-0 space-y-1 pr-3">
        <strong className="block truncate text-[13px] font-semibold">
          {entry.label}
        </strong>
        <span className="block truncate text-xs text-muted-foreground">
          {t(entry.app.pluginSlug === "iyw-openfilm" ? "film" : "projectHint")}
        </span>
      </span>
      {active && (
        <Check className="absolute top-2 right-2 size-4 rounded-full bg-primary p-0.5 text-primary-foreground" />
      )}
    </button>
  )
}

export function Creators({
  entry,
  select,
}: {
  entry: AppEntry
  select: (id: string) => void
}) {
  const t = useTranslations("WorkbenchApps")
  const { catalog } = useWorkbenchApps()
  const creators = catalog.apps.filter((item) => item.mode === "project")
  return (
    <>
      <legend className="mb-3 text-sm font-medium">{t("createWith")}</legend>
      <div className="grid max-h-44 gap-3 overflow-y-auto p-0.5 sm:grid-cols-2">
        {creators.map((item) => (
          <Creator
            key={item.id}
            entry={item}
            active={item.id === entry.id}
            choose={() => select(item.id)}
          />
        ))}
      </div>
    </>
  )
}

type Fields = {
  name: string
  setName: (value: string) => void
  existing?: AppEntry
  parent: string
  pick: () => void
}
export function ProjectFields({
  name,
  setName,
  existing,
  parent,
  pick,
}: Fields) {
  const t = useTranslations("WorkbenchApps")
  return (
    <>
      <label className="grid gap-2 text-sm font-medium">
        {t("name")}
        <Input
          autoFocus
          required
          maxLength={80}
          value={name}
          onChange={(e) => setName(e.target.value)}
          className="h-10 font-normal"
          placeholder={t("placeholder")}
        />
      </label>
      {!existing && (
        <div className="flex items-center gap-3 text-xs">
          <span
            className="min-w-0 flex-1 truncate text-muted-foreground"
            title={parent}
          >
            {parent || t("location")}
          </span>
          <Button type="button" variant="outline" size="sm" onClick={pick}>
            <FolderOpen />
            {t("pick")}
          </Button>
        </div>
      )}
    </>
  )
}
