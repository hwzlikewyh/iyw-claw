"use client"

import { Plus, Trash2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { BotAvatar } from "./bot-avatar"
import type { BotGroupsWorkspace } from "./use-bot-groups-workspace"

export function BotManagementDialog({
  workspace,
}: {
  workspace: BotGroupsWorkspace
}) {
  const t = useTranslations("BotGroups")
  return (
    <Dialog open onOpenChange={(open) => !open && workspace.setDialog(null)}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t("manageBots")}</DialogTitle>
        </DialogHeader>
        <div className="max-h-[55dvh] overflow-y-auto">
          {workspace.bots.map((bot) => (
            <BotEntry key={bot.id} bot={bot} workspace={workspace} />
          ))}
          {!workspace.bots.length && (
            <p className="py-4 text-center text-sm text-muted-foreground">
              {t("noBotsYet")}
            </p>
          )}
        </div>
        <Button onClick={() => workspace.openDialog("profile")}>
          <Plus className="size-4" />
          {t("newBot")}
        </Button>
      </DialogContent>
    </Dialog>
  )
}

function BotEntry({
  bot,
  workspace,
}: {
  bot: BotGroupsWorkspace["bots"][number]
  workspace: BotGroupsWorkspace
}) {
  const t = useTranslations("BotGroups")
  return (
    <div className="flex items-center gap-2 border-b py-1 last:border-0">
      <button
        type="button"
        className="flex min-w-0 flex-1 items-center gap-2 rounded-md p-2 text-left text-sm hover:bg-muted"
        onClick={() => workspace.openDialog("profile", bot)}
      >
        <BotAvatar index={bot.avatar} />
        <span className="truncate">{bot.name}</span>
      </button>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={t("deleteTitle", { name: bot.name })}
        title={t("deleteBot")}
        onClick={() =>
          workspace.requestDelete({
            kind: "profile",
            id: bot.id,
            name: bot.name,
          })
        }
      >
        <Trash2 className="size-4 text-destructive" />
      </Button>
    </div>
  )
}
