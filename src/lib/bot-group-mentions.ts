import type { BotGroup, BotProfile } from "./types"

export function enabledGroupBots(group: BotGroup): BotProfile[] {
  return group.members.filter(({ bot }) => bot.enabled).map(({ bot }) => bot)
}

// 这里只决定输入框显示哪位成员的智能体设置。显式 @、全员和接力由宿主统一解析。
export function composerBot(
  group: BotGroup,
  editingId: number | null,
  mentions: BotProfile[]
) {
  const bots = enabledGroupBots(group)
  const choices = mentions.length ? mentions : bots
  const target =
    group.replyMode === "selected" && !mentions.length
      ? group.selectedBotId
      : editingId
  return choices.find((bot) => bot.id === target) ?? choices[0]
}

export function groupMention(name: string) {
  return { text: `@${name} `, append: true }
}

// 输入框仅预览接收人；服务端在写入消息的同一事务内再次按当前成员和权限寻址。
export function previewMentions(text: string, bots: BotProfile[]): number[] {
  if (!text.includes("@")) return []
  const plain = text
    .toLowerCase()
    .replace(/\[(?:\\.|[^\]\\\n])*\]\((?:iyw-claw|file):\/\/[^)\n]*\)/gu, " ")
    .replace(/<quoted_room_history>[\s\S]*?(?:<\/quoted_room_history>|$)/g, " ")
    .replace(/^(?:\s*(?:&gt;|>)| {4}|\t).*$/gm, " ")
    .replace(/~~~[\s\S]*?(?:~~~|$)|\x60{3}[\s\S]*?(?:\x60{3}|$)/g, " ")
    .replace(
      /\x60[^\x60\n]*\x60|"[^"\n]*"|'[^'\n]*'|“[^”\n]*”|「[^」\n]*」|『[^』\n]*』|‘[^’\n]*’|@(?:[/~\\]|[a-z]:[/\\])\S+/g,
      " "
    )
  const ordered = [...bots].sort((a, b) => b.name.length - a.name.length)
  const result = new Set<number>()
  const pattern = /(^|[^\p{L}\p{N}_.@/\\#])@/gu
  for (let match = pattern.exec(plain); match; match = pattern.exec(plain)) {
    const rest = plain.slice(pattern.lastIndex)
    const matches = (name: string) =>
      rest.startsWith(name) &&
      !/^[\p{L}\p{N}_/\\]/u.test(rest.slice(name.length))
    const named = ordered.find((bot) => matches(bot.name.toLowerCase()))
    const alias = ["everyone", "所有人"].find(matches)
    if (alias && (!named || named.name.length <= alias.length))
      return bots.map((bot) => bot.id)
    if (named) result.add(named.id)
  }
  return [...result]
}

// 手输的 @ 也要保留已点名成员的身份，直到草稿里相应的名字被删掉。
export function draftRecipients(
  text: string,
  members: BotProfile[],
  previous: BotProfile[]
) {
  const removed = previous.filter(
    (old) => !members.some((bot) => bot.id === old.id && bot.name === old.name)
  )
  const ids = previewMentions(text, members)
  const removedIds = removed.length ? previewMentions(text, removed) : []
  const next = [
    ...members.filter(({ id }) => ids.includes(id)),
    ...removed.filter(({ id }) => removedIds.includes(id)),
  ]
  return next.length === previous.length &&
    next.every(
      (bot, index) =>
        bot.id === previous[index].id && bot.name === previous[index].name
    )
    ? previous
    : next
}
