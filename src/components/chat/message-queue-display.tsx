"use client"

import { useCallback, type PointerEvent } from "react"
import { Reorder, useDragControls } from "motion/react"
import {
  ArrowUp,
  Clock3,
  GripVertical,
  Pencil,
  RotateCcw,
  X,
} from "lucide-react"
import { useNow, useTranslations } from "next-intl"
import { cn } from "@/lib/utils"
import type { QueuedMessage } from "@/hooks/use-message-queue"
import type { QueueActivity } from "@/hooks/use-queue-setup"
import { formatElapsedLabel } from "@/lib/format-elapsed"
import { isQueuedInputDraft } from "@/lib/queued-input-drafts"

interface MessageQueueDisplayProps {
  queue: QueuedMessage[]
  activity?: QueueActivity
  onReorder: (items: QueuedMessage[]) => void
  onEdit: (id: string) => void
  onDelete: (id: string) => void
  onRetry: (id: string) => void
  onSendNow?: (id: string) => void
  editingItemId: string | null
}

interface QueueItemProps {
  item: QueuedMessage
  index: number
  activity?: QueueActivity
  isEditing: boolean
  onEdit: (id: string) => void
  onDelete: (id: string) => void
  onRetry: (id: string) => void
  onSendNow?: (id: string) => void
}

const TICK_MS = 1_000

function QueueProgress({
  activity,
  queuedAt,
}: {
  activity: QueueActivity
  queuedAt: number
}) {
  const t = useTranslations("Folder.chat.messageQueue")
  const tTime = useTranslations("Folder.chat.liveTurnStats")
  const elapsed = useNow({ updateInterval: TICK_MS }).getTime() - queuedAt
  return (
    <span
      role="status"
      title={t(activity.stage)}
      className="flex max-w-[50%] shrink-0 items-center gap-1 text-muted-foreground"
    >
      <Clock3 aria-hidden="true" className="size-3 shrink-0" />
      <span className="truncate">{t(activity.stage)}</span>
      {elapsed >= TICK_MS && (
        <span aria-hidden="true" className="shrink-0 tabular-nums">
          {formatElapsedLabel(elapsed, tTime)}
        </span>
      )}
    </span>
  )
}

function QueueItem({
  item,
  index,
  activity,
  isEditing,
  onEdit,
  onDelete,
  onRetry,
  onSendNow,
}: QueueItemProps) {
  const t = useTranslations("Folder.chat.messageQueue")
  const dragControls = useDragControls()

  const startDrag = useCallback(
    (event: PointerEvent<HTMLButtonElement>) => {
      event.preventDefault()
      event.stopPropagation()
      dragControls.start(event)
    },
    [dragControls]
  )

  return (
    <Reorder.Item
      as="div"
      value={item}
      dragListener={false}
      dragControls={dragControls}
      className={cn(
        "flex items-center gap-1 rounded-md border px-1.5 py-1 text-[10px] leading-none select-none [text-box-trim:both] [text-box-edge:cap_alphabetic]",
        "bg-muted/40 border-border/70",
        isEditing && "border-primary/50 bg-primary/5"
      )}
    >
      <button
        type="button"
        className="shrink-0 cursor-grab touch-none active:cursor-grabbing p-0"
        onPointerDown={startDrag}
      >
        <GripVertical className="h-3 w-3 text-muted-foreground/60" />
      </button>
      <span className="shrink-0 font-mono text-[10px] text-muted-foreground/70">
        #{index + 1}
      </span>
      <span className="min-w-0 flex-1 truncate text-[10px] text-foreground/80">
        {item.draft.displayText}
      </span>
      {activity && (
        <QueueProgress activity={activity} queuedAt={item.queuedAt} />
      )}
      {onSendNow && !item.blocked && !activity ? (
        <button
          type="button"
          onClick={() => onSendNow(item.id)}
          className="flex shrink-0 items-center gap-0.5 rounded-sm px-1 py-0.5 text-[10px] text-primary hover:bg-primary/10 disabled:opacity-40"
          title={t("sendNow")}
        >
          <ArrowUp className="size-3" />
          {t("sendNow")}
        </button>
      ) : null}
      <button
        type="button"
        onClick={() => onEdit(item.id)}
        className="shrink-0 rounded-sm p-0.5 hover:bg-muted-foreground/15 text-muted-foreground"
        title={t("editItem")}
      >
        <Pencil className="h-2.5 w-2.5" />
      </button>
      {!isEditing && (item.blocked || activity?.canRetry) ? (
        <button
          type="button"
          onClick={() => onRetry(item.id)}
          className="flex shrink-0 items-center gap-1 rounded-sm px-1 py-0.5 text-primary hover:bg-primary/10"
          aria-label={t("retryItem")}
          title={t("retryItem")}
        >
          <RotateCcw aria-hidden="true" className="size-3" />
          {t("retryItem")}
        </button>
      ) : null}
      <button
        type="button"
        onClick={() => onDelete(item.id)}
        className="shrink-0 rounded-sm p-0.5 hover:bg-muted-foreground/15 text-muted-foreground"
        title={t("deleteItem")}
      >
        <X className="h-2.5 w-2.5" />
      </button>
    </Reorder.Item>
  )
}

export function MessageQueueDisplay({
  queue,
  activity,
  onReorder,
  onEdit,
  onDelete,
  onRetry,
  onSendNow,
  editingItemId,
}: MessageQueueDisplayProps) {
  const t = useTranslations("Folder.chat.agentInput")
  if (queue.length === 0) return null

  return (
    <div className="max-h-28 overflow-y-auto pb-1">
      {queue[0].blocked && isQueuedInputDraft(queue[0].id) ? (
        <p role="status" className="px-1 pb-1 text-xs text-muted-foreground">
          {t("savedForRetry")}
        </p>
      ) : null}
      <Reorder.Group
        as="div"
        axis="y"
        values={queue}
        onReorder={onReorder}
        className="flex flex-col gap-0.5"
      >
        {queue.map((item, index) => (
          <QueueItem
            key={item.id}
            item={item}
            index={index}
            activity={index === 0 && !item.blocked ? activity : undefined}
            isEditing={editingItemId === item.id}
            onEdit={onEdit}
            onDelete={onDelete}
            onRetry={onRetry}
            onSendNow={onSendNow}
          />
        ))}
      </Reorder.Group>
    </div>
  )
}
