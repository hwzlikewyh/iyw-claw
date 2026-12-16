"use client"

import dynamic from "next/dynamic"
import type { ReactNode } from "react"
import { ArrowLeft, Layers } from "lucide-react"
import { useTranslations } from "next-intl"
import {
  useActiveArtwork,
  useArtworkOpener,
} from "@/contexts/artwork-panel-context"
import { artworkFormat } from "@/lib/binary-preview"
import { splitAbsPath } from "@/lib/file-open-target"
import type { TaskArtifactInfo } from "@/lib/api"
import { BinaryRenderer, BinaryFilePreview } from "../files/binary-file-preview"
import type { ArtworkResult } from "../files/artwork/generated-artwork"
import { resultIdentity } from "../files/artwork/generated-artwork"
import { PreviewAction } from "../files/preview-action"

const LayerStack = dynamic(
  () => import("../files/artwork/layer-stack").then((m) => m.LayerStack),
  { ssr: false }
)

export function ArtworkSidebar({ children }: { children: ReactNode }) {
  const active = useActiveArtwork()
  if (!active) return children
  const { selection, close } = active
  return "file" in selection ? (
    <SidebarFrame close={close} title={selection.file.displayName}>
      <FileArtwork file={selection.file} />
    </SidebarFrame>
  ) : (
    <GeneratedResults
      key={resultIdentity(selection.results[selection.index])}
      results={selection.results}
      start={selection.index}
      close={close}
    />
  )
}

function SidebarFrame({
  close,
  title,
  children,
  control,
}: {
  close: () => void
  title: string
  children: ReactNode
  control?: ReactNode
}) {
  const t = useTranslations("Folder.artworkPreview")
  return (
    <section
      aria-label={t("title")}
      className="flex min-h-0 min-w-0 flex-1 flex-col bg-background text-foreground"
    >
      <header className="flex min-h-10 shrink-0 items-center gap-1 border-b px-1.5 py-1">
        <PreviewAction label={t("showAll")} onClick={close}>
          <ArrowLeft className="size-4" />
        </PreviewAction>
        <Layers
          aria-hidden
          className="size-3.5 shrink-0 text-muted-foreground"
        />
        <h2
          title={title}
          className="min-w-0 flex-1 truncate px-1 text-xs font-medium"
        >
          {title}
        </h2>
        {control}
      </header>
      <div className="min-h-0 flex-1">{children}</div>
    </section>
  )
}

function GeneratedResults({
  results,
  start: index,
  close,
}: {
  results: ArtworkResult[]
  start: number
  close: () => void
}) {
  const open = useArtworkOpener()
  const t = useTranslations("Folder.artworkPreview")
  const current = results[index] ?? results[0]
  const title =
    current.kind === "layers" ? t("stack") : current.kind.toUpperCase()
  const control = results.length > 1 && (
    <select
      aria-label={t("batchSelect")}
      className="max-w-24 rounded border bg-background p-1 text-xs"
      value={index}
      onChange={(e) =>
        open?.({ results, index: e.currentTarget.selectedIndex })
      }
    >
      {results.map((_, i) => (
        <option key={i} value={i}>
          {i + 1} / {results.length}
        </option>
      ))}
    </select>
  )
  return (
    <SidebarFrame title={title} close={close} control={control}>
      {current.kind === "layers" ? (
        <LayerStack key={index} result={current} />
      ) : (
        <BinaryRenderer
          key={index}
          src={current.url}
          title={title}
          kind={current.kind}
          expectedFrames={current.expectedFrames}
        />
      )}
    </SidebarFrame>
  )
}

function FileArtwork({ file }: { file: TaskArtifactInfo }) {
  const t = useTranslations("Folder.artworkPreview")
  const kind = artworkFormat(file.path) ?? artworkFormat(file.displayName)
  const local = splitAbsPath(file.path)
  if (kind && file.kind === "url" && /^https?:\/\//i.test(file.path))
    return (
      <BinaryRenderer kind={kind} title={file.displayName} src={file.path} />
    )
  if (kind && local && file.kind === "file")
    return (
      <BinaryFilePreview
        key={file.path}
        kind={kind}
        rootPath={local.rootPath}
        path={local.ioPath}
      />
    )
  return (
    <p role="alert" className="p-3 text-sm">
      {t("network")}
    </p>
  )
}
