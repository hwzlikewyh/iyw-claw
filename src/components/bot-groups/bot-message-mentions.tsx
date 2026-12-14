import { Children, useMemo, type ReactNode } from "react"
import type { BotGroup, BotProfile } from "@/lib/types"
import { BotAvatar } from "./bot-avatar"

function renderMentions(text: string, bots: BotProfile[]) {
  const parts: ReactNode[] = []
  let offset = 0
  for (const match of text.matchAll(/(?<![\p{L}\p{N}_.@/\\#])@/gu)) {
    const start = match.index
    if (start < offset) continue
    const tail = text.slice(start + 1)
    const bot = bots.find(
      ({ name }) =>
        tail.startsWith(name) &&
        !/^[\p{L}\p{N}_/\\]/u.test(tail.slice(name.length))
    )
    if (
      !bot ||
      bots.some((other) => other.id !== bot.id && other.name === bot.name)
    )
      continue
    parts.push(text.slice(offset, start))
    parts.push(
      <span
        key={start}
        className="inline-flex items-center gap-1 rounded-md bg-muted px-1 align-middle text-sm"
      >
        <BotAvatar index={bot.avatar} className="size-4" />@{bot.name}
      </span>
    )
    offset = start + 1 + bot.name.length
  }
  if (!parts.length) return text
  parts.push(text.slice(offset))
  return parts
}

export function useBotMentionComponents(members?: BotGroup["members"]) {
  return useMemo(() => {
    if (!members?.length) return
    const bots = members
      .map(({ bot }) => bot)
      .sort((a, b) => b.name.length - a.name.length)
    return {
      p: function MentionParagraph({ children }: { children?: ReactNode }) {
        return (
          <p>
            {Children.map(children, (child) =>
              typeof child === "string" ? renderMentions(child, bots) : child
            )}
          </p>
        )
      },
    }
  }, [members])
}
