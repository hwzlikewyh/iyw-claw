"use client"

import dynamic from "next/dynamic"
import { useState } from "react"
import { useTranslations } from "next-intl"
import { Loader2 } from "lucide-react"
import type { BinaryPreviewKind } from "@/lib/binary-preview"
import {
  usePreviewResource,
  usePreviewVisibility,
  useUrlPreviewResource,
} from "./use-preview-resource"
import type { ResourceState } from "./preview-resource-client"
import { MediaPreview } from "./media-preview"
import { Button } from "@/components/ui/button"

const PdfPreview = dynamic(
  () => import("./pdf-preview").then((mod) => mod.PdfPreview),
  { ssr: false }
)
const ModelPreview = dynamic(
  () => import("./model-preview").then((mod) => mod.ModelPreview),
  { ssr: false }
)
const ArtworkPreview = dynamic(
  () => import("./artwork/artwork-preview").then((mod) => mod.ArtworkPreview),
  { ssr: false }
)
const GifPreview = dynamic(
  () => import("./artwork/gif-preview").then((mod) => mod.GifPreview),
  { ssr: false }
)

export function BinaryRenderer({
  src,
  title,
  kind,
  expectedFrames,
}: {
  src: string
  title: string
  kind: BinaryPreviewKind
  expectedFrames?: number
}) {
  if (kind === "gif")
    return (
      <GifPreview src={src} title={title} expectedFrames={expectedFrames} />
    )
  if (kind === "pdf" || kind === "ai")
    return <PdfPreview src={src} title={title} illustrator={kind === "ai"} />
  if (kind === "psd" || kind === "svg")
    return <ArtworkPreview src={src} title={title} kind={kind} />
  if (kind === "model") return <ModelPreview src={src} title={title} />
  return <MediaPreview src={src} kind={kind} title={title} />
}

export function BinaryFilePreview(props: {
  rootPath: string
  path: string
  kind: BinaryPreviewKind
}) {
  const [attempt, setAttempt] = useState(0)
  return (
    <BinaryResourcePreview
      key={attempt}
      {...props}
      onRetry={() => setAttempt((value) => value + 1)}
    />
  )
}

/// 外部存储文件（如知识库）预览：字节经后端预览租约转发，渲染与工作区文件一致。
export function BinaryUrlPreview(props: {
  url: string
  title: string
  kind: BinaryPreviewKind
}) {
  const [attempt, setAttempt] = useState(0)
  return (
    <BinaryUrlResourcePreview
      key={attempt}
      {...props}
      onRetry={() => setAttempt((value) => value + 1)}
    />
  )
}

function BinaryResourcePreview({
  rootPath,
  path,
  kind,
  onRetry,
}: {
  rootPath: string
  path: string
  kind: BinaryPreviewKind
  onRetry: () => void
}) {
  const { ref, visible } = usePreviewVisibility()
  const state = usePreviewResource(rootPath, path, visible)
  return (
    <div ref={ref} className="h-full min-h-0">
      <BinaryResourceBody
        state={state}
        visible={visible}
        title={path}
        kind={kind}
        onRetry={onRetry}
      />
    </div>
  )
}

function BinaryUrlResourcePreview({
  url,
  title,
  kind,
  onRetry,
}: {
  url: string
  title: string
  kind: BinaryPreviewKind
  onRetry: () => void
}) {
  const { ref, visible } = usePreviewVisibility()
  const state = useUrlPreviewResource(url, visible)
  return (
    <div ref={ref} className="h-full min-h-0">
      <BinaryResourceBody
        state={state}
        visible={visible}
        title={title}
        kind={kind}
        onRetry={onRetry}
      />
    </div>
  )
}

function BinaryResourceBody({
  state,
  visible,
  title,
  kind,
  onRetry,
}: {
  state: ResourceState | null
  visible: boolean
  title: string
  kind: BinaryPreviewKind
  onRetry: () => void
}) {
  const t = useTranslations("Folder.chat.workspaceFiles")
  const labels = useTranslations("Folder.previewControls")
  return state?.error ? (
    <div className="p-4">
      <p role="alert" className="mb-3 text-sm text-destructive">
        {t("previewError")}
      </p>
      <Button size="sm" variant="outline" onClick={onRetry}>
        {labels("retry")}
      </Button>
    </div>
  ) : state?.resource && visible ? (
    <BinaryRenderer
      key={state.resource.url}
      src={state.resource.url}
      title={title}
      kind={kind}
    />
  ) : (
    <div className="flex h-full items-center justify-center gap-2 text-xs text-muted-foreground">
      <Loader2 className="size-4 animate-spin" />
      {t("loadingPreview")}
    </div>
  )
}
