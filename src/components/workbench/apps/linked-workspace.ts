"use client"

import { useState } from "react"
import {
  useBotGroupsWorkspace,
  type BotGroupsWorkspace,
} from "@/components/bot-groups/use-bot-groups-workspace"
import type { BotGroup, BotGroupTopic, BotProfile } from "@/lib/types"
import { useGroupLink } from "./group-link"
import { useLinkedGroup } from "./task-status"

// 话题选择按当前账号和项目保留，不改变主群聊页的路由。
export function useLinkedWorkspace(
  entryId: string,
  topicId: number | undefined,
  select: (id: number) => void
) {
  const group = useLinkedGroup(entryId)
  const workspace = useBotGroupsWorkspace(group ?? null)
  const bind = useGroupLink()
  const [dialog, setDialog] = useState<BotGroupsWorkspace["dialog"]>(null)
  const [editingBot, setEditingBot] = useState<BotProfile | null>(null)
  const topic = group?.topics.find((item) => item.id === topicId)
  function link(target: BotGroup) {
    bind(target, undefined, entryId)
    setDialog(null)
  }
  const handleTopicCreated = (created: BotGroupTopic) => {
    if (!group || group.id !== created.groupId) return
    const topics = [
      created,
      ...group.topics.filter((item) => item.id !== created.id),
    ]
    workspace.updateGroup({ ...group, topics })
    select(created.id)
    setDialog(null)
  }
  const local: BotGroupsWorkspace = {
    ...workspace,
    group,
    topic,
    dialog,
    setDialog,
    editingBot,
    openDialog: (kind, bot) => {
      setEditingBot(bot ?? null)
      setDialog(kind)
    },
    open: (_, id) => {
      if (id != null) select(id)
    },
    createTopic: () => setDialog("topic"),
    handleGroupCreated: (created) => {
      workspace.updateGroup(created)
      link(created)
    },
    handleTopicCreated,
  }
  return { workspace: local, link, group, topic }
}
