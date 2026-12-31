"use client"

import { useState } from "react"
import { House, PanelLeft, Settings, SlidersHorizontal } from "lucide-react"
import { useTranslations } from "next-intl"
import { SidebarAccountSettings } from "@/components/layout/sidebar-account-settings"
import { useSidebarContext } from "@/contexts/sidebar-context"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { Button } from "@/components/ui/button"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { useWorkbenchApps } from "./provider"

export function ExpandList() {
  const { isOpen, toggle } = useSidebarContext()
  const t = useTranslations("Folder.folderTitleBar")
  return isOpen ? null : (
    <Button
      data-expand-list
      variant="ghost"
      size="icon-sm"
      title={t("showSidebar")}
      aria-label={t("showSidebar")}
      aria-expanded={false}
      className="mx-1 self-center rounded-lg text-muted-foreground"
      onClick={toggle}
    >
      <PanelLeft className="size-[18px]" />
    </Button>
  )
}

function useSettingsItems(openSettings: () => void) {
  const t = useTranslations("WorkbenchApps")
  const apps = useWorkbenchApps()
  const visible = useBrandVisibility()
  const home = apps.entries.get(apps.preferences.home ?? "")
  const items = [
    {
      show: apps.catalog.allowed,
      icon: PanelLeft,
      label: t("customize"),
      action: () => apps.setDialog({ kind: "settings" }),
    },
    {
      show: visible("settings"),
      icon: Settings,
      label: t("appSettings"),
      action: openSettings,
    },
    {
      show: apps.catalog.allowed,
      icon: House,
      label: t("openHome"),
      action: () => (home ? void apps.openEntry(home) : apps.select("work")),
    },
  ]
  return { home, items: items.filter((item) => item.show) }
}

function RailSettings({ openSettings }: { openSettings: () => void }) {
  const t = useTranslations("WorkbenchApps")
  const [open, setOpen] = useState(false)
  const { home, items } = useSettingsItems(openSettings)
  if (!items.length) return null
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button
          variant="ghost"
          size="icon"
          className="size-10 rounded-xl text-muted-foreground"
          title={t("settings")}
          aria-label={t("settings")}
        >
          <SlidersHorizontal className="size-[19px]" />
        </Button>
      </PopoverTrigger>
      <PopoverContent
        side="right"
        align="end"
        sideOffset={10}
        collisionPadding={8}
        className="w-64 gap-1 rounded-2xl p-3 shadow-lg"
      >
        <h2 className="px-2 py-1 text-base font-semibold">{t("settings")}</h2>
        {items.map(({ icon: Icon, label, action }) => (
          <Button
            key={label}
            variant="ghost"
            className="justify-start gap-2 rounded-lg px-2 text-[13px]"
            onClick={() => {
              setOpen(false)
              action()
            }}
          >
            <Icon />
            {label}
            {Icon === House && (
              <span className="ml-auto max-w-24 truncate text-xs text-muted-foreground">
                {home?.label ?? t("workspace")}
              </span>
            )}
          </Button>
        ))}
      </PopoverContent>
    </Popover>
  )
}

export function RailFooter() {
  return (
    <div className="mt-auto flex shrink-0 flex-col items-center gap-0.5 pt-1.5">
      <div className="mb-1.5 w-8 border-t" />
      <SidebarAccountSettings
        compact
        renderSettings={(openSettings) => (
          <RailSettings openSettings={openSettings} />
        )}
      />
    </div>
  )
}
