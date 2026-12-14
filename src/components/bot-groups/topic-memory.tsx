"use client"

import { useRef, useState } from "react"
import { Brain } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog"
import type { BotGroup, BotGroupTopic, BotGroupMessage } from "@/lib/types"

const HISTORY_WINDOW = 40
const PREVIEW_LENGTH = 150

interface Props {
  topic: BotGroupTopic
  group: BotGroup
  messages: BotGroupMessage[]
}

export function TopicMemory({ topic, group, messages }: Props) {
  const t = useTranslations("BotGroups.memory")
  const [open, setOpen] = useState(false)
  const [author, setAuthor] = useState("all")
  const recent = messages
    .filter((m) => m.topicId === topic.id)
    .slice(-HISTORY_WINDOW)
    .reverse()
  const visible = recent.filter(
    (m) =>
      author === "all" ||
      (m.senderKind === "user" ? author === "user" : String(m.botId) === author)
  )
  const target = useRef<number | null>(null)
  const jump = (id: number) => {
    target.current = id
    setOpen(false)
  }
  const focusMessage = (event: Event) => {
    if (target.current === null) return
    const message = document.getElementById("topic-message-" + target.current)
    target.current = null
    if (!message) return
    event.preventDefault()
    message.focus({ preventScroll: true })
    message.scrollIntoView({ block: "center" })
  }
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button
          size="icon-sm"
          variant="ghost"
          title={t("title")}
          aria-label={t("title")}
        >
          <Brain className="size-4" />
        </Button>
      </DialogTrigger>
      <DialogContent
        onCloseAutoFocus={focusMessage}
        className="max-h-[80vh] min-w-0 overflow-y-auto [overflow-wrap:anywhere]"
      >
        <DialogHeader>
          <DialogTitle>
            {t("title")} · {topic.title}
          </DialogTitle>
          <DialogDescription>{t("hint")}</DialogDescription>
        </DialogHeader>
        <select
          aria-label={t("author")}
          value={author}
          className="min-w-0 rounded-md border bg-background p-2 text-sm"
          onChange={(event) => setAuthor(event.target.value)}
        >
          <option value="all">{t("all")}</option>
          <option value="user">{t("user")}</option>
          {group.members.map(({ bot }) => (
            <option key={bot.id} value={String(bot.id)}>
              {bot.name}
            </option>
          ))}
        </select>
        <ul className="divide-y border-l pl-3">
          {visible.map((m) => (
            <li key={m.id}>
              <button
                type="button"
                className="block w-full rounded-md p-2 text-left text-sm hover:bg-muted"
                onClick={() => jump(m.id)}
              >
                <span className="block text-xs text-muted-foreground">
                  {m.botName || t(m.senderKind)} ·{" "}
                  {new Date(m.createdAt).toLocaleString()}
                </span>
                <span className="line-clamp-2 break-all">
                  {Array.from(m.content).slice(0, PREVIEW_LENGTH).join("")}
                </span>
              </button>
            </li>
          ))}
        </ul>
        {!visible.length && (
          <p className="text-sm text-muted-foreground">{t("empty")}</p>
        )}
      </DialogContent>
    </Dialog>
  )
}
