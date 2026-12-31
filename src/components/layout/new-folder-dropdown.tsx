"use client"

import { FolderPlus, Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { cn } from "@/lib/utils"
import { useProjectActions } from "./use-new-project"
import { useOptionalApps } from "@/components/workbench/apps/provider"

export function NewFolderDropdown({
  showLabel = false,
  buttonClassName,
  onOpened,
}: {
  showLabel?: boolean
  buttonClassName?: string
  onOpened?: () => void
}) {
  const t = useTranslations("SidebarDesign")
  const { pending, addProject } = useProjectActions()
  const apps = useOptionalApps()
  if (!useBrandVisibility()("projects.add")) return null
  return (
    <Button
      variant={showLabel ? "outline" : "ghost"}
      size="icon"
      className={cn(
        showLabel ? "h-9 w-full justify-start gap-2 px-3 text-xs" : "h-6 w-6",
        "hover:text-foreground/80",
        buttonClassName
      )}
      title={t("addProject")}
      aria-label={t("addProject")}
      aria-busy={pending}
      disabled={pending}
      onClick={async () => {
        if (apps) return apps.setDialog({ kind: "project" })
        if (await addProject()) onOpened?.()
      }}
    >
      {pending ? (
        <Loader2 className="size-3.5 shrink-0 animate-spin" />
      ) : (
        <FolderPlus className="size-3.5 shrink-0" />
      )}
      {showLabel && <span>{t("addProject")}</span>}
    </Button>
  )
}
