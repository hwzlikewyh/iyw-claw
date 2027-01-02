"use client"

import { useEffect, useState, type RefObject } from "react"
import {
  AlarmClock,
  CirclePause,
  ListFilter,
  Play,
  Route,
  Sparkles,
  Trash2,
  Cpu,
  ShieldCheck,
} from "lucide-react"
import { ModelIcon } from "@/components/chat/model-icon"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import {
  bindConfirmation,
  type Confirmation,
  type SocialPrompt,
} from "./plugin-social-confirm"

const glyphs = {
  run: Play,
  schedule: AlarmClock,
  read: ListFilter,
  analyze: Sparkles,
  pause: CirclePause,
  remove: Trash2,
}

function ModelRow({ model }: { model: NonNullable<SocialPrompt["model"]> }) {
  const group = model.kind === "group"
  const Fallback = group ? Route : Cpu
  return (
    <span className="inline-flex min-w-0 items-center gap-2">
      {model.icon ? (
        <ModelIcon src={model.icon} className="size-5" />
      ) : (
        <Fallback className="size-4 shrink-0" />
      )}
      <span className="wrap-anywhere">
        {group ? "路由组 · " : ""}
        {model.name}
      </span>
    </span>
  )
}

function Scope({ prompt }: { prompt: SocialPrompt }) {
  const { targets, rows, model } = prompt
  if (!targets && !rows && !model) return null
  return (
    <div className="overflow-hidden rounded-2xl bg-background ring-1 ring-border">
      {targets?.length ? (
        <div
          className="max-h-36 overflow-y-auto border-b px-4 py-3 focus-visible:outline-offset-[-2px]"
          tabIndex={targets.length > 1 ? 0 : undefined}
        >
          {targets.map((target, i) => (
            <p
              key={i}
              dir="auto"
              className="wrap-anywhere text-base font-semibold leading-6"
            >
              {target}
            </p>
          ))}
        </div>
      ) : null}
      <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-2.5 px-4 py-3 text-sm">
        {rows?.map(([key, value]) => (
          <div className="contents" key={key}>
            <dt className="text-muted-foreground">{key}</dt>
            <dd className="text-right tabular-nums wrap-anywhere">{value}</dd>
          </div>
        ))}
        {model && (
          <>
            <dt className="text-muted-foreground">使用模型</dt>
            <dd className="flex min-w-0 justify-end">
              <ModelRow model={model} />
            </dd>
            {model.channelLabel && (
              <>
                <dt className="text-muted-foreground">模型渠道</dt>
                <dd className="text-right tabular-nums wrap-anywhere">
                  {model.channelLabel}
                </dd>
              </>
            )}
          </>
        )}
      </dl>
    </div>
  )
}

export function SocialConfirmDialog({
  frame,
  instance,
}: {
  frame: RefObject<HTMLIFrameElement | null>
  instance: string
}) {
  const [pending, setPending] = useState<Confirmation | null>(null)
  useEffect(() => {
    const element = frame.current
    if (element) return bindConfirmation(element, setPending)
  }, [frame, instance])
  if (!pending) return null
  const { prompt, finish } = pending
  const Glyph = glyphs[prompt.kind]
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) finish(false)
      }}
    >
      <DialogContent
        className="max-h-[calc(100dvh-2rem)] max-w-[28rem] overflow-y-auto gap-4 rounded-3xl bg-muted p-5 sm:p-6"
        onEscapeKeyDown={(e) => e.stopPropagation()}
        onCloseAutoFocus={(e) => {
          e.preventDefault()
          frame.current?.focus({ preventScroll: true })
        }}
      >
        <DialogHeader className="flex flex-row items-center gap-3">
          <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-background ring-1 ring-border">
            <Glyph className="size-5" aria-hidden />
          </span>
          <div className="grid min-w-0 gap-0.5">
            <DialogTitle className="font-semibold">{prompt.title}</DialogTitle>
            <DialogDescription className="text-[13px]">
              {prompt.subtitle}
            </DialogDescription>
          </div>
        </DialogHeader>
        <Scope prompt={prompt} />
        <div className="flex gap-2 text-[13px] leading-5 text-muted-foreground">
          <ShieldCheck className="mt-0.5 size-4 shrink-0" aria-hidden />
          <p>{prompt.notice}</p>
        </div>
        <DialogFooter className="flex-row justify-end gap-2">
          <Button
            type="button"
            variant="outline"
            className="min-w-20 rounded-xl bg-background"
            onClick={() => finish(false)}
          >
            取消
          </Button>
          <Button
            type="button"
            variant={prompt.kind === "remove" ? "destructive" : "default"}
            className="min-w-24 rounded-xl"
            onClick={() => finish(true)}
          >
            {prompt.action}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
