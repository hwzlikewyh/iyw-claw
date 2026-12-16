"use client"

import { useEffect, useRef, useState } from "react"
import { Download, Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { ArtworkError } from "./artwork-source"
import { saveArtwork } from "./artwork-save"

export interface ExportLayer {
  src: string
  name: string
  visible: boolean
}

type Format = "psd" | "svg"

function useExport(layers: ExportLayer[]) {
  const [busy, setBusy] = useState<Format | null>(null)
  const [status, setStatus] = useState<
    "saveSuccess" | "exportLimit" | "saveError" | null
  >(null)
  const job = useRef<AbortController | null>(null)
  useEffect(() => () => job.current?.abort(), [])
  async function download(format: Format) {
    if (job.current) return
    const controller = new AbortController()
    job.current = controller
    setStatus(null)
    setBusy(format)
    try {
      const { exportStack } = await import("./stack-writer")
      const file = await exportStack(layers, format, controller.signal)
      if (
        !controller.signal.aborted &&
        (await saveArtwork(file, "layers." + format))
      )
        setStatus("saveSuccess")
    } catch (error) {
      if (!controller.signal.aborted)
        setStatus(
          error instanceof ArtworkError && error.reason === "limit"
            ? "exportLimit"
            : "saveError"
        )
    } finally {
      job.current = null
      if (!controller.signal.aborted) setBusy(null)
    }
  }
  return { busy, status, download }
}

export function LayerExport({ layers }: { layers: ExportLayer[] }) {
  const t = useTranslations("Folder.artworkPreview")
  const { busy, status, download } = useExport(layers)
  return (
    <footer className="shrink-0 border-t p-2">
      <div className="grid grid-cols-1 gap-1.5 @min-[250px]:grid-cols-2">
        {(["psd", "svg"] as const).map((format) => (
          <Button
            type="button"
            size="sm"
            variant={format === "psd" ? "default" : "outline"}
            className="h-8 min-w-0 gap-1 px-1 text-xs"
            disabled={!!busy}
            key={format}
            onClick={() => void download(format)}
          >
            {busy === format ? (
              <Loader2 className="size-3.5 animate-spin" />
            ) : (
              <Download className="size-3.5" />
            )}
            {busy === format
              ? t("saving")
              : t(format === "psd" ? "exportPsd" : "exportSvg")}
          </Button>
        ))}
      </div>
      {status && (
        <p role="status" className="mt-1.5 text-xs text-muted-foreground">
          {t(status)}
        </p>
      )}
    </footer>
  )
}
