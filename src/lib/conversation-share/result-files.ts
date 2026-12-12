import type { TaskArtifactInfo } from "@/lib/api"
import type { MessageTurn } from "@/lib/types"
import {
  resolveArtifactRegistration,
  resolveReplyItems,
} from "@/components/message/current-reply-artifacts"
import type { ShareCandidate } from "./types"

export function shareResultFiles(
  turns: MessageTurn[],
  artifacts: TaskArtifactInfo[],
  folderPath?: string
): ShareCandidate[] {
  const eligible = artifacts.filter(
    (item) =>
      item.status === "available" &&
      (item.kind === "file" || item.kind === "url")
  )
  const results = new Map<number, ShareCandidate>()
  const outputs = new Map<string, string | null>()
  for (const turn of turns) {
    for (const block of turn.blocks) {
      if (block.type === "tool_result" && block.tool_use_id) {
        outputs.set(
          block.tool_use_id,
          block.is_error ? null : block.output_preview
        )
      }
    }
  }
  for (const turn of turns) {
    if (turn.role !== "assistant") continue
    for (const item of findTurnResults(turn, eligible, {
      folderPath,
      outputs,
    })) {
      if (results.has(item.id)) continue
      results.set(item.id, {
        reference: `artifact_${item.id}`,
        messageId: turn.id,
        name: item.displayName,
        ...(item.kind === "url" || /^https?:\/\//i.test(item.path)
          ? { uri: item.path }
          : { path: item.path }),
      })
    }
  }
  return [...results.values()]
}

function findTurnResults(
  turn: MessageTurn,
  items: TaskArtifactInfo[],
  {
    folderPath,
    outputs,
  }: { folderPath?: string; outputs: Map<string, string | null> }
) {
  const calls = turn.blocks.flatMap((block, index) =>
    block.type === "tool_use"
      ? [
          {
            toolName: block.tool_name,
            input: block.input_preview,
            output: block.tool_use_id
              ? outputs.get(block.tool_use_id)
              : adjacentToolOutput(turn.blocks[index + 1]),
          },
        ]
      : []
  )
  const registration = resolveArtifactRegistration(calls)
  const direct = items.filter((item) => item.messageId === turn.id)
  return registration.hasCall
    ? [...direct, ...resolveReplyItems(registration, items, folderPath)]
    : direct
}

function adjacentToolOutput(block: MessageTurn["blocks"][number] | undefined) {
  if (block?.type === "tool_result" && !block.tool_use_id && !block.is_error) {
    return block.output_preview
  }
}
