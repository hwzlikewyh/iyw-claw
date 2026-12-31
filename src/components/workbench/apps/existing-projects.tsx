"use client"

import { ChevronRight, FolderOpen } from "lucide-react"
import { useTranslations } from "next-intl"
import { useProjectActions } from "@/components/layout/use-new-project"
import { isLocalDesktop } from "@/lib/platform"
import { EntryIcon } from "./rail"
import { useWorkbenchApps } from "./provider"

export function ExistingProjects({ busy }: { busy: boolean }) {
  const t = useTranslations("WorkbenchApps")
  const { setDialog, select } = useWorkbenchApps()
  const { addProject, pending } = useProjectActions()
  async function openFolder() {
    if (await addProject()) {
      setDialog(null)
      select("work", false)
    }
  }
  return (
    <div className="space-y-4 border-t pt-4">
      <button
        type="button"
        disabled={pending || busy}
        onClick={openFolder}
        className="flex w-full items-center gap-3 rounded-xl border bg-sidebar p-3 text-left hover:bg-accent"
      >
        <FolderOpen className="size-8 rounded-lg bg-primary/10 p-2 text-primary" />
        <span className="min-w-0 flex-1 text-sm">
          {t(isLocalDesktop() ? "local" : "remote")}
          <span className="block text-xs text-muted-foreground">
            {t("regular")}
          </span>
        </span>
        <ChevronRight className="size-4" />
      </button>
      <RecentProjects locked={pending || busy} />
    </div>
  )
}

function RecentProjects({ locked }: { locked: boolean }) {
  const t = useTranslations("WorkbenchApps")
  const { entries, openEntry } = useWorkbenchApps()
  const recent = [...entries.values()].filter((item) => item.project)
  return (
    <>
      {" "}
      {recent.length > 0 && (
        <div>
          <h3 className="mb-2 text-sm font-medium">{t("recent")}</h3>
          <div className="max-h-40 overflow-y-auto">
            {recent.map((item) => (
              <button
                key={item.id}
                disabled={locked}
                type="button"
                onClick={() => void openEntry(item)}
                className="flex h-10 w-full items-center gap-2 rounded-lg px-2 text-left text-[13px] hover:bg-accent"
              >
                <EntryIcon entry={item} compact />
                <span className="min-w-0 flex-1 truncate">{item.label}</span>
                <span className="max-w-[45%] truncate text-xs text-muted-foreground">
                  {item.app.label}
                </span>
              </button>
            ))}
          </div>
        </div>
      )}
    </>
  )
}
