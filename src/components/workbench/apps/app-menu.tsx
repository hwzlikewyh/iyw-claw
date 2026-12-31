"use client"

import {
  Ellipsis,
  FileText,
  Maximize2,
  PanelRightOpen,
  SlidersHorizontal,
  SquareArrowOutUpRight,
  X,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { createPortal } from "react-dom"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { useWorkbenchApps } from "./provider"

type MenuProps = {
  toggle: () => void
  close?: () => void
  detach?: () => void
  moving?: boolean
}
export function AppMenu(props: MenuProps) {
  const { launch, tools } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  if (!launch || !tools) return null
  return createPortal(
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          title={t("more")}
          aria-label={t("more")}
          size="icon-sm"
          variant="ghost"
          className="rounded-lg text-muted-foreground max-sm:size-6"
        >
          <Ellipsis />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="min-w-44">
        <MenuItems {...props} />
      </DropdownMenuContent>
    </DropdownMenu>,
    tools
  )
}
function MenuItems({ toggle, close, detach, moving }: MenuProps) {
  const { launch, cancel, setDialog } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  const tp = useTranslations("PluginPanels")
  if (!launch) return null
  const entry = launch.entry
  return (
    <>
      {entry.project && (
        <DropdownMenuItem
          className="min-[1041px]:hidden"
          onSelect={() => setDialog({ kind: "notes", id: entry.id })}
        >
          <FileText />
          {t("notes")}
        </DropdownMenuItem>
      )}
      <DropdownMenuItem onSelect={toggle}>
        <Maximize2 />
        {tp("maximize")}
      </DropdownMenuItem>
      {detach && (
        <DropdownMenuItem disabled={moving} onSelect={detach}>
          <SquareArrowOutUpRight />
          {tp(moving ? "openingWindow" : "detachApp")}
        </DropdownMenuItem>
      )}
      <DropdownMenuItem onSelect={cancel}>
        <PanelRightOpen />
        {t("toPanel")}
      </DropdownMenuItem>
      <DropdownMenuItem onSelect={() => setDialog({ kind: "settings" })}>
        <SlidersHorizontal />
        {t("manage")}
      </DropdownMenuItem>
      {!entry.project && close && (
        <>
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={close}>
            <X />
            {tp("closeApp", { name: entry.label })}
          </DropdownMenuItem>
        </>
      )}
    </>
  )
}
