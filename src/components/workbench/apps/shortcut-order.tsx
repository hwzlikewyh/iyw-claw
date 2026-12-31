"use client"

import { useState, type PointerEvent } from "react"
import { ChevronDown, ChevronUp, GripVertical } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { cn } from "@/lib/utils"
import type { AppEntry, Placement } from "./entries"
import { EntryIcon } from "./entry-icon"
import { useWorkbenchApps } from "./provider"

type Position = Exclude<Placement, "none">
type Drag = { id: string; pointer: number; target?: number }
type RowEvent = PointerEvent<HTMLLIElement>

function itemAt(event: RowEvent) {
  const { clientX, clientY, currentTarget } = event
  const hit = currentTarget.ownerDocument.elementFromPoint(clientX, clientY)
  const row = hit?.closest<HTMLLIElement>("li[data-order-index]")
  if (!row || row.parentElement !== currentTarget.parentElement) return
  return Number(row.dataset.orderIndex)
}

// 只捕获列表内部的移动，避开桌面宿主的文件拖放。
function beginDrag(event: RowEvent, id: string) {
  if (!event.isPrimary || event.button !== 0) return
  const target = event.target
  if (!(target instanceof Element) || target.closest("button")) return
  if (event.pointerType === "touch" && !target.closest("[data-order-handle]"))
    return
  event.currentTarget.setPointerCapture(event.pointerId)
  return { id, pointer: event.pointerId }
}

function useOrder(place: Position, items: AppEntry[]) {
  const { preferences } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  const [message, setMessage] = useState("")
  const [drag, setDrag] = useState<Drag>()
  function move(id: string, to: number) {
    const entry = items.find((item) => item.id === id)
    const target = items[to]
    if (!entry || !target || !preferences.moveTo(id, target.id, place)) return
    setMessage(t("reordered", { name: entry.label, position: to + 1 }))
  }
  function over(event: RowEvent) {
    if (drag?.pointer !== event.pointerId) return
    const target = itemAt(event)
    if (drag.target !== target) setDrag({ ...drag, target })
  }
  function drop(event: RowEvent) {
    if (drag?.pointer !== event.pointerId) return
    const target = itemAt(event)
    setDrag(undefined)
    if (target !== undefined) move(drag.id, target)
  }
  function cancel(event: RowEvent) {
    if (drag?.pointer === event.pointerId) setDrag(undefined)
  }
  const index = items.findIndex((item) => item.id === drag?.id)
  return {
    drag,
    setDrag,
    cancel,
    over,
    drop,
    index,
    message,
    move,
    count: items.length,
  }
}

type RowProps = {
  entry: AppEntry
  index: number
  order: ReturnType<typeof useOrder>
}

function MoveButtons({ entry, index, order }: RowProps) {
  const t = useTranslations("WorkbenchApps")
  return (["up", "down"] as const).map((key) => {
    const up = key === "up"
    const Icon = up ? ChevronUp : ChevronDown
    const target = index + (up ? -1 : 1)
    const blocked = target < 0 || target >= order.count
    const label = t(key, { name: entry.label })
    return (
      <Button
        type="button"
        key={key}
        variant="ghost"
        size="icon-xs"
        className="size-7 rounded-md text-muted-foreground hover:text-foreground aria-disabled:cursor-default aria-disabled:opacity-30 max-sm:size-10"
        aria-disabled={blocked}
        title={label}
        aria-label={label}
        onClick={(event) => {
          if (blocked) return
          const button = event.currentTarget
          order.move(entry.id, target)
          requestAnimationFrame(() =>
            button.scrollIntoView({ block: "nearest" })
          )
        }}
      >
        <Icon className="size-4" />
      </Button>
    )
  })
}

function OrderRow(props: RowProps) {
  const { entry, index, order } = props
  const { drag, setDrag } = order
  const moving = drag?.id === entry.id
  const insertion = !moving && drag?.target === index
  const canMove = order.count > 1
  return (
    <li
      data-order-index={index}
      onDragStart={(event) => event.preventDefault()}
      onPointerDown={(event) => {
        if (canMove && !drag) setDrag(beginDrag(event, entry.id))
      }}
      onPointerMove={order.over}
      onPointerUp={order.drop}
      onPointerCancel={order.cancel}
      onLostPointerCapture={order.cancel}
      className={cn(
        "flex min-h-10 min-w-0 items-center gap-1 rounded-md border-y-2 border-transparent px-1 text-[13px] select-none hover:bg-accent/60",
        canMove && "cursor-grab active:cursor-grabbing",
        moving && "opacity-45",
        insertion &&
          (order.index > index ? "border-t-primary" : "border-b-primary")
      )}
    >
      <span
        data-order-handle
        className={cn(
          "-ml-1 flex h-9 w-6 shrink-0 items-center justify-center text-muted-foreground/60",
          canMove ? "touch-none" : "invisible"
        )}
      >
        <GripVertical aria-hidden className="size-3.5" />
      </span>
      <EntryIcon compact entry={entry} />
      <span className="mx-1 min-w-0 flex-1 truncate" title={entry.label}>
        {entry.label}
      </span>
      {canMove && <MoveButtons {...props} />}
    </li>
  )
}

function OrderGroup({ place }: { place: Position }) {
  const t = useTranslations("WorkbenchApps")
  const { pinned } = useWorkbenchApps()
  const items = pinned(place)
  const order = useOrder(place, items)
  const name = t(place === "rail" ? "rail" : "pinned")
  return (
    <section>
      <h4 className="mb-1 text-xs font-medium text-muted-foreground">{name}</h4>
      <ol aria-label={name} className="-mx-1">
        {items.map((entry, index) => (
          <OrderRow key={entry.id} entry={entry} index={index} order={order} />
        ))}
      </ol>
      {!items.length && (
        <p className="py-2 text-xs text-muted-foreground">
          {t("arrangeEmpty")}
        </p>
      )}
      <span role="status" className="sr-only">
        {order.message}
      </span>
    </section>
  )
}

export function ShortcutOrder() {
  const t = useTranslations("WorkbenchApps")
  return (
    <section className="space-y-3 border-t pt-4">
      <div className="flex flex-wrap items-baseline justify-between gap-1">
        <h3 className="text-sm font-semibold">{t("pinOrder")}</h3>
        <span className="text-xs text-muted-foreground">{t("arrange")}</span>
      </div>
      <OrderGroup place="rail" />
      <OrderGroup place="workspace" />
    </section>
  )
}
