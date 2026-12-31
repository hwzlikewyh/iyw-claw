import { useBrandVisibility } from "@/lib/brand-visibility"
import { createPortal } from "react-dom"
import { useProjectChat } from "@/components/workbench/apps/project-chat"
import type { ReactNode } from "react"
import { Bot, MessageCircleQuestionMark } from "lucide-react"
import { useOptionalApps } from "@/components/workbench/apps/provider"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { ConversationShareButton } from "@/components/share/conversation-share-button"
import { useConversationBots } from "@/components/bot-groups/conversation-bots-context"
import { ConversationBotButton } from "@/components/bot-groups/conversation-bot-dialog"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"

const MAX_TITLE_LENGTH = 12

function SwitchBot() {
  const t = useTranslations("WorkbenchApps")
  const apps = useOptionalApps()
  if (!apps) return null
  const showBots = () => {
    apps.select("bots", false)
    requestAnimationFrame(() =>
      document.getElementById("workbench-bot-search")?.focus()
    )
  }
  return (
    <Button
      variant="ghost"
      size="sm"
      className="h-7 gap-1.5 px-2 text-xs text-muted-foreground"
      onClick={showBots}
    >
      <Bot className="size-4" />
      {t("switchBot")}
    </Button>
  )
}

export function ConversationTaskToolbar({
  title,
  task,
  onSideQuestion,
  permissionHistory,
}: {
  title?: string
  task?: ReactNode
  permissionHistory?: ReactNode
  onSideQuestion?: (question: string) => boolean
}) {
  const visible = useBrandVisibility()
  const participants = useConversationBots()
  const project = useProjectChat()
  if (project) {
    if (!project.assistantTools || !participants || participants.readOnly)
      return null
    return createPortal(
      <ConversationBotButton participants={participants} />,
      project.assistantTools
    )
  }
  const caption = participants?.direct.bot?.name ?? title
  const characters = Array.from(caption ?? "")
  const displayTitle =
    characters.length > MAX_TITLE_LENGTH
      ? `${characters.slice(0, MAX_TITLE_LENGTH).join("")}…`
      : caption
  return (
    <div className="conversation-task-toolbar">
      {caption && (
        <h1
          className="conversation-toolbar-title"
          title={caption}
          aria-label={title}
        >
          {displayTitle}
        </h1>
      )}
      <div className="conversation-task-toolbar-slot">{task}</div>
      <div className="conversation-toolbar-actions flex shrink-0 items-center gap-1">
        {participants?.directId && participants.enabled ? (
          <SwitchBot />
        ) : (
          participants &&
          !participants.directId &&
          !participants.readOnly && (
            <ConversationBotButton participants={participants} />
          )
        )}
        {visible("side-question") && onSideQuestion && (
          <SideQuestionButton onAsk={onSideQuestion} />
        )}
        {visible("permission-history") && permissionHistory}
        <ConversationShareButton />
      </div>
    </div>
  )
}

function SideQuestionButton({
  onAsk,
}: {
  onAsk: (question: string) => boolean
}) {
  const t = useTranslations("SideQuestion")
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="ghost"
          size="icon-sm"
          className="conversation-side-question"
          aria-label={t("title")}
          onClick={() => onAsk("")}
        >
          <MessageCircleQuestionMark className="size-4" />
        </Button>
      </TooltipTrigger>
      <TooltipContent>{t("title")}</TooltipContent>
    </Tooltip>
  )
}
