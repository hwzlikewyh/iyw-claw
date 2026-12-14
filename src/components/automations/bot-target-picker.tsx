import { useTranslations } from "next-intl"
import { useBotGroups } from "@/contexts/bot-groups-context"
import type { AutomationConfig, BotGroup } from "@/lib/types"
import { BotAvatar } from "@/components/bot-groups/bot-avatar"

type Target = AutomationConfig["bot_target"]

export function findBotTopic(groups: BotGroup[], value: Target | null) {
  if (!value) return
  return groups.find(
    (group) =>
      group.id === value.groupId &&
      group.topics.some((topic) => topic.id === value.topicId)
  )
}

function initialTarget(group: BotGroup) {
  const enabled = group.members.filter((m) => m.bot.enabled)
  return {
    groupId: group.id,
    topicId: group.topics.length === 1 ? group.topics[0].id : 0,
    botId: enabled.length === 1 ? enabled[0].bot.id : 0,
  }
}

export function BotTargetPicker({
  value,
  change,
}: {
  value: Target
  change: (v: Target) => void
}) {
  const t = useTranslations("BotGroups")
  const { groups, enabled, loading, error, reload } = useBotGroups()
  if (!enabled && !value) return null
  const group = groups.find((g) => g.id === value?.groupId)
  const bots = group?.members.map((m) => m.bot).filter((b) => b.enabled) ?? []
  const current = bots.find((b) => b.id === value?.botId)
  const cls = "min-w-0 w-full rounded-md border bg-background p-2 text-sm"
  return (
    <div className="grid gap-2">
      <select
        className={cls}
        aria-label={t("title")}
        disabled={enabled && loading}
        value={value?.groupId ?? ""}
        onChange={(event) => {
          const selected = groups.find(
            (g) => g.id === Number(event.target.value)
          )
          change(selected ? initialTarget(selected) : undefined)
        }}
      >
        <option value="">
          {enabled && loading ? t("loading") : t("individualTask")}
        </option>
        {value && !group && (
          <option value={value.groupId}>{t("missingTarget")}</option>
        )}
        {!groups.length && !error && !loading && (
          <option disabled value="empty">
            {t("emptyGroups")}
          </option>
        )}
        {groups.map((g) => (
          <option key={g.id} value={g.id}>
            {t("title")} · {g.name}
          </option>
        ))}
      </select>
      {error && (
        <button type="button" onClick={() => void reload()}>
          {t("retryGroups")}
        </button>
      )}
      {group && value && (
        <>
          <select
            className={cls}
            aria-label={t("topics")}
            value={value.topicId}
            onChange={(e) =>
              change({ ...value, topicId: Number(e.target.value) })
            }
          >
            {!group.topics.some((x) => x.id === value.topicId) && (
              <option disabled value={value.topicId}>
                {value.topicId ? t("missingTarget") : t("topics")}
              </option>
            )}
            {group.topics.map((x) => (
              <option key={x.id} value={x.id}>
                {x.title}
              </option>
            ))}
          </select>
          <div className="flex items-center gap-2">
            {current && <BotAvatar index={current.avatar} />}
            <select
              className={cls}
              aria-label={t("replyBy")}
              value={value.botId}
              onChange={(e) =>
                change({ ...value, botId: Number(e.target.value) })
              }
            >
              {!current && (
                <option disabled value={value.botId}>
                  {value.botId ? t("missingTarget") : t("selectedBot")}
                </option>
              )}
              {bots.map((b) => (
                <option key={b.id} value={b.id}>
                  @{b.name}
                </option>
              ))}
            </select>
          </div>
          <p className="text-xs text-muted-foreground">
            {current && findBotTopic(groups, value)
              ? t("taskHint")
              : t("missingTarget")}
          </p>
        </>
      )}
    </div>
  )
}
