"use client"

import { useEffect, useState } from "react"
import { Dialog as DialogPrimitive } from "radix-ui"
import { XIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { useTranslations } from "next-intl"
import { listTaskArtifacts, type TaskArtifactInfo } from "@/lib/api"
import { TaskArtifactPreview } from "@/components/layout/task-artifact-preview"

function ArtifactBody({
  id,
  conversationId,
}: {
  id: number
  conversationId: number
}) {
  const t = useTranslations("Folder.taskArtifacts")
  const [artifact, setArtifact] = useState<TaskArtifactInfo | null>(null)
  const [failed, setFailed] = useState(false)
  const [attempt, setAttempt] = useState(0)

  useEffect(() => {
    let active = true
    async function load() {
      if (
        !Number.isSafeInteger(id) ||
        !Number.isSafeInteger(conversationId) ||
        id < 1 ||
        conversationId < 1
      )
        throw new Error("Invalid artifact")
      for (let page = 1; active; page += 1) {
        const batch = await listTaskArtifacts({
          conversationId,
          page,
          pageSize: 100,
        })
        if (!active) return
        const match = batch.items.find((item) => item.id === id)
        if (match) {
          setArtifact(match)
          return
        }
        if (!batch.items.length || page * batch.pageSize >= batch.total) break
      }
      if (active) setFailed(true)
    }
    void load().catch(() => {
      if (active) setFailed(true)
    })
    return () => {
      active = false
    }
  }, [id, conversationId, attempt])

  if (artifact)
    return <TaskArtifactPreview artifact={artifact} className="h-full" />
  if (failed)
    return (
      <div
        role="alert"
        className="grid h-full place-content-center gap-3 text-center text-sm"
      >
        {t("artifactUnavailable")}
        <button
          onClick={() => {
            setFailed(false)
            setAttempt((value) => value + 1)
          }}
        >
          {t("retry")}
        </button>
      </div>
    )
  return (
    <div role="status" className="grid h-full place-content-center">
      {t("loading")}
    </div>
  )
}

export function NativeArtifactPreview(props: {
  id: number
  conversationId: number
  view: string
}) {
  const t = useTranslations("Folder.taskArtifacts")
  const close = () => {
    const host = window as Window & {
      ipc?: { postMessage: (message: string) => void }
    }
    host.ipc?.postMessage(props.view)
  }
  return (
    <DialogPrimitive.Root
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogPrimitive.Content
        aria-describedby={undefined}
        className="fixed inset-0 overflow-hidden rounded-4xl bg-background outline-none"
      >
        <DialogPrimitive.Title className="sr-only">
          {t("open")}
        </DialogPrimitive.Title>
        <ArtifactBody id={props.id} conversationId={props.conversationId} />
        <DialogPrimitive.Close asChild>
          <Button
            variant="ghost"
            size="icon-sm"
            className="absolute top-2 right-2 hover:text-destructive focus-visible:text-destructive"
            aria-label="Close"
          >
            <XIcon />
          </Button>
        </DialogPrimitive.Close>
      </DialogPrimitive.Content>
    </DialogPrimitive.Root>
  )
}
