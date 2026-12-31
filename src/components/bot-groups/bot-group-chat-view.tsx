"use client"

import {
  ChevronDown,
  Hash,
  MessageSquarePlus,
  PanelLeft,
  Settings2,
  UsersRound,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { BotAvatar } from "./bot-avatar"
import {
  BotMessageActions,
  type BotMessageControls,
} from "./bot-message-actions"
import { useBotMentionComponents } from "./bot-message-mentions"
import { TopicMemory } from "./topic-memory"
import { useSidebarContext } from "@/contexts/sidebar-context"
import { useIsMobile } from "@/hooks/use-mobile"
import {
  Message,
  MessageContent,
  MessageResponse,
} from "@/components/ai-elements/message"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import type { BotGroup, BotGroupMessage, BotGroupTopic } from "@/lib/types"
import type { BotGroupsWorkspace } from "./use-bot-groups-workspace"

interface HeaderProps {
  messages: BotGroupMessage[]
  group: BotGroup
  topic: BotGroupTopic
  workspace: BotGroupsWorkspace
  onMention: (name: string) => void
}

export function BotGroupHeader(props: HeaderProps) {
  const { group, topic, workspace } = props
  const t = useTranslations("BotGroups")
  const title = useTranslations("Folder.folderTitleBar")
  const { toggle } = useSidebarContext()
  const mobile = useIsMobile()
  return (
    <header className="flex min-h-12 shrink-0 items-center gap-2 border-b px-3 sm:px-5">
      {mobile ? (
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={toggle}
          aria-label={title("showSidebar")}
        >
          <PanelLeft className="size-4" />
        </Button>
      ) : (
        <UsersRound
          className="size-4 shrink-0 text-muted-foreground"
          aria-hidden
        />
      )}
      <h1 className="flex min-w-0 flex-1 items-center gap-2 text-sm">
        <span className="max-w-[48%] truncate font-semibold" title={group.name}>
          {group.name}
        </span>
        <Hash className="size-3.5 shrink-0 text-muted-foreground" aria-hidden />
        <span className="truncate" title={topic.title}>
          {topic.title}
        </span>
      </h1>
      <TopicMemory
        key={topic.id}
        topic={topic}
        group={group}
        messages={props.messages}
      />
      <MemberMenu {...props} />
      <Button
        variant="ghost"
        size="icon-sm"
        title={t("newTopic")}
        aria-label={t("newTopic")}
        onClick={() => workspace.createTopic(group)}
      >
        <MessageSquarePlus className="size-4" />
      </Button>
      <Button
        variant="ghost"
        size="icon-sm"
        title={t("groupSettings")}
        aria-label={t("groupSettings")}
        onClick={() => workspace.openDialog("settings")}
      >
        <Settings2 className="size-4" />
      </Button>
    </header>
  )
}

export function MemberMenu({
  group,
  workspace,
  onMention,
}: Pick<HeaderProps, "group" | "workspace" | "onMention">) {
  const t = useTranslations("BotGroups")
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          size="sm"
          variant="ghost"
          className="gap-1 text-xs text-muted-foreground"
        >
          <span aria-hidden className="mr-1 hidden -space-x-1.5 sm:flex">
            {group.members.slice(0, 3).map(({ bot }) => (
              <span
                key={bot.id}
                title={bot.name}
                className="grid size-6 place-items-center rounded-full border bg-background"
              >
                <BotAvatar index={bot.avatar} />
              </span>
            ))}
          </span>
          {t("members")} {group.members.length}
          <ChevronDown className="size-3" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        className="max-h-[70vh] w-60 overflow-y-auto"
      >
        <DropdownMenuLabel>{t("mentionMember")}</DropdownMenuLabel>
        {group.members.map(({ bot }) => (
          <DropdownMenuItem
            key={bot.id}
            disabled={!bot.enabled}
            onSelect={() => onMention(bot.name)}
          >
            <BotAvatar index={bot.avatar} />
            <span className="min-w-0 truncate">@{bot.name}</span>
            <span className="ml-auto shrink-0 text-xs text-muted-foreground">
              {getAgentDisplayName(bot.agentType)}
            </span>
          </DropdownMenuItem>
        ))}
        <DropdownMenuSeparator />
        <DropdownMenuLabel>{t("editBot")}</DropdownMenuLabel>
        {group.members.map(({ bot }) => (
          <DropdownMenuItem
            key={bot.id}
            onSelect={() => workspace.openDialog("profile", bot)}
          >
            <BotAvatar index={bot.avatar} />
            <span className="truncate">{bot.name}</span>
          </DropdownMenuItem>
        ))}
        <DropdownMenuSeparator />
        <DropdownMenuItem onSelect={() => workspace.openDialog("profile")}>
          {t("newBot")}
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => workspace.openDialog("manageBots")}>
          {t("manageBots")}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function BotGroupMessageRow({
  message,
  members,
  avatar,
  onEditBot,
  controls,
}: {
  avatar?: number
  members?: BotGroup["members"]
  message: BotGroupMessage
  onEditBot?: (botId: number) => void
  controls?: BotMessageControls
}) {
  const t = useTranslations("BotGroups")
  const components = useBotMentionComponents(members)
  const user = message.senderKind === "user"
  const botId = message.botId
  return (
    <Message from={user ? "user" : "assistant"} className="group/bot-message">
      <div
        className={`mb-1.5 flex items-center gap-2 text-xs text-muted-foreground ${user ? "justify-end" : ""}`}
      >
        {botId != null && (
          <BotAvatar
            index={avatar ?? message.botAvatar ?? undefined}
            className="size-7 text-lg"
          />
        )}
        {botId !== null && onEditBot ? (
          <button
            className="font-medium text-foreground hover:underline"
            onClick={() => onEditBot(botId)}
          >
            {message.botName ?? t("bot")}
          </button>
        ) : (
          <span>{user ? t("you") : (message.botName ?? t("system"))}</span>
        )}
        <time dateTime={message.createdAt}>
          {formatTime(message.createdAt)}
        </time>
      </div>
      <div
        className={
          user
            ? "flex min-w-0 max-w-full flex-wrap-reverse items-end justify-end gap-1"
            : "min-w-0"
        }
      >
        {user && (
          <BotMessageActions
            message={message}
            controls={controls}
            className={messageActionsClass}
          />
        )}
        <MessageContent
          className={
            user ? "min-w-0 group-[.is-user]:ml-0" : "overflow-visible"
          }
        >
          <MessageResponse components={components} softBreaks={user}>
            {message.content}
          </MessageResponse>
        </MessageContent>
        {!user && (
          <BotMessageActions
            message={message}
            controls={controls}
            className={messageActionsClass}
          />
        )}
      </div>
    </Message>
  )
}

const messageActionsClass =
  "shrink-0 text-muted-foreground transition-opacity group-hover/bot-message:opacity-100 focus-within:opacity-100 sm:[@media(hover:hover)]:opacity-0"

function formatTime(value: string) {
  const date = new Date(value)
  return Number.isNaN(date.getTime())
    ? ""
    : date.toLocaleTimeString(undefined, {
        hour: "2-digit",
        minute: "2-digit",
      })
}

export function BotGroupEmptyTopic() {
  const t = useTranslations("BotGroups")
  return (
    <div className="flex h-full flex-col items-center justify-center gap-2 px-5 text-center text-muted-foreground">
      <UsersRound className="mb-1 size-7" aria-hidden />
      <p className="text-sm font-medium text-foreground">{t("emptyTopic")}</p>
      <p className="text-xs">{t("mentionHint")}</p>
    </div>
  )
}
