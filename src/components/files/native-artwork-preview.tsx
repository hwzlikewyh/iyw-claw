"use client"

import { useEffect, useState } from "react"
import { useTranslations } from "next-intl"
import {
  BinaryFilePreview,
  BinaryRenderer,
  BinaryUrlPreview,
} from "./binary-file-preview"
import type { ArtworkFormat } from "@/lib/binary-preview"

type Source = {
  kind: ArtworkFormat | "model" | "pdf"
  title: string
  expectedFrames?: number
} & (
  | { src: string; library?: boolean }
  | { root: string; file: string }
)

function readSource(): Source | null {
  const { __iywArtwork: source } = window as Window & { __iywArtwork?: Source }
  if (!source || !["psd", "ai", "svg", "gif", "model", "pdf"].includes(source.kind))
    return null
  if ("src" in source) return /^https?:\/\//i.test(source.src) ? source : null
  if (!source.root || !source.file || /[/\\]/.test(source.file)) return null
  return source
}

export function NativeArtworkPreview() {
  const [source, setSource] = useState<Source | null | undefined>(undefined)
  const t = useTranslations("Folder.artworkPreview")
  useEffect(() => {
    setSource(readSource())
    const close = () => setSource(undefined)
    window.addEventListener("iyw-preview-close", close)
    return () => window.removeEventListener("iyw-preview-close", close)
  }, [])
  if (source === undefined) return null
  if (source === null) return <p role="alert">{t("invalid")}</p>
  return (
    <div className="@container flex h-full min-h-0 flex-col overflow-hidden">
      {"src" in source && source.library ? (
        <BinaryUrlPreview
          url={source.src}
          title={source.title}
          kind={source.kind}
        />
      ) : "src" in source ? (
        <BinaryRenderer {...source} />
      ) : (
        <BinaryFilePreview
          rootPath={source.root}
          path={source.file}
          kind={source.kind}
        />
      )}
    </div>
  )
}
