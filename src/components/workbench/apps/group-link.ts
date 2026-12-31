"use client"

import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { useBotGroups } from "@/contexts/bot-groups-context"
import type { BotGroup } from "@/lib/types"
import { updatePreferences } from "./preferences"
import { useOptionalApps } from "./provider"

// 项目和群聊共用同一份关联。只替换当前视图已知的绑定，保留其他窗口的新选择。
export function useGroupLink() {
  const apps = useOptionalApps()
  const { enabled, loading, error, groups } = useBotGroups()
  const t = useTranslations("WorkbenchApps")
  return (group: BotGroup, from?: string, to?: string) => {
    if (!apps?.scope || !enabled || group.conversationId) return
    const known = apps.preferences.groupEntries
    updatePreferences(apps.scope, ({ groupEntries }) => {
      const others = Object.keys(groupEntries).filter(
        (key) => Number(key) !== group.id && groupEntries[key] === to
      )
      const conflict = others.some(
        (key) =>
          known[key] !== to || groups.some((item) => item.id === Number(key))
      )
      if (
        groupEntries[group.id] !== from ||
        conflict ||
        (others.length && (loading || error))
      ) {
        toast.error(t("linkChanged"))
        return
      }
      // 群目录读取成功后，才允许替换已经不存在的旧群。
      for (const key of others) delete groupEntries[key]
      if (to) groupEntries[group.id] = to
      else delete groupEntries[group.id]
    })
  }
}
