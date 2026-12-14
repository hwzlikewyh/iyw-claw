"use client"

import { useCallback, useEffect, useMemo, useState } from "react"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import { listBotProfiles, updateBotGroup } from "@/lib/bot-group-api"
import { toErrorMessage } from "@/lib/app-error"
import type { BotGroupReplyMode, BotProfile } from "@/lib/types"

export function useBotGroupsWorkspace() {
  const navigation = useBotGroups()
  const { group, updateGroup, reload } = navigation
  const [bots, setBots] = useState<BotProfile[]>([])
  const [error, setError] = useState<string | null>(null)
  const allFolders = useAppWorkspaceStore((state) => state.allFolders)
  const folders = useMemo(
    () => allFolders.filter((folder) => folder.kind === "regular"),
    [allFolders]
  )
  const [saving, setSaving] = useState(false)
  const [ready, setReady] = useState(false)

  useEffect(() => {
    let closed = false
    void listBotProfiles()
      .then((items) => {
        if (!closed) {
          setBots(items)
          setReady(true)
        }
      })
      .catch((cause) => {
        if (!closed) setError(toErrorMessage(cause))
      })
    return () => {
      closed = true
    }
  }, [])

  const handleBotSaved = useCallback(
    (saved: BotProfile) => {
      setBots((prev) =>
        [...prev.filter((bot) => bot.id !== saved.id), saved].sort(
          (left, right) => left.name.localeCompare(right.name)
        )
      )
      void reload()
    },
    [reload]
  )

  const changeReply = async (
    replyMode: BotGroupReplyMode,
    selectedBotId: number | null
  ) => {
    if (!group || saving) return
    setSaving(true)
    setError(null)
    try {
      updateGroup(
        await updateBotGroup({
          id: group.id,
          name: group.name,
          replyMode,
          selectedBotId,
        })
      )
    } catch (cause) {
      setError(toErrorMessage(cause))
    } finally {
      setSaving(false)
    }
  }

  return {
    ...navigation,
    bots,
    folders,
    ready,
    error: navigation.error ?? error,
    saving,
    changeReply,
    handleBotSaved,
  }
}

export type BotGroupsWorkspace = ReturnType<typeof useBotGroupsWorkspace>
