"use client"

import { useCallback, useEffect, useMemo, useState } from "react"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import {
  listBotProfiles,
  updateBotGroup,
  watchBotGroups,
} from "@/lib/bot-group-api"
import { toErrorMessage } from "@/lib/app-error"
import type { BotGroup, BotGroupReplyMode, BotProfile } from "@/lib/types"

export function useBotGroupsWorkspace(linked?: BotGroup | null) {
  const navigation = useBotGroups()
  const { updateGroup, reload } = navigation
  const group = linked === undefined ? navigation.group : linked
  const [bots, setBots] = useState<BotProfile[]>([])
  const [error, setError] = useState<string | null>(null)
  const allFolders = useAppWorkspaceStore((state) => state.folders)
  const folders = useMemo(
    () => allFolders.filter((folder) => folder.kind === "regular"),
    [allFolders]
  )
  const [saving, setSaving] = useState(false)
  const [ready, setReady] = useState(false)

  useEffect(() => {
    let closed = false
    let sequence = 0
    const refreshProfiles = () => {
      const request = ++sequence
      void listBotProfiles()
        .then((items) => {
          if (!closed && request === sequence) {
            setBots(items)
            setReady(true)
          }
        })
        .catch((cause) => {
          if (!closed && request === sequence) setError(toErrorMessage(cause))
        })
    }
    const dispose = watchBotGroups("catalog", refreshProfiles)
    return () => {
      closed = true
      dispose()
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
    group: group ?? undefined,
    topic: linked === undefined ? navigation.topic : linked?.topics[0],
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
