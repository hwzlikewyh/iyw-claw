"use client"

import { useEffect, useState } from "react"
import { useTranslations } from "next-intl"
import { withSandboxCsp } from "@/lib/html-preview-inline"

export function DiagramOrHtmlPreview({
  language,
  source,
  initiallyOpen = false,
}: {
  language: string
  source: string
  initiallyOpen?: boolean
}) {
  const t = useTranslations("ConversationFeatures")
  const [preview, setPreview] = useState(initiallyOpen)
  const [output, setOutput] = useState<{
    source: string
    url?: string
    error?: string
  } | null>(null)
  const html = language === "html"
  useEffect(() => {
    if (!preview || html) return
    const controller = new AbortController()
    let url: string | undefined
    void import("@/lib/plantuml-engine")
      .then(({ renderPlantUml }) =>
        renderPlantUml(source, {
          dark: document.documentElement.classList.contains("dark"),
          signal: controller.signal,
        })
      )
      .then((svg) => {
        if (controller.signal.aborted) return
        url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }))
        setOutput({ source, url })
      })
      .catch((error: unknown) => {
        if (!controller.signal.aborted)
          setOutput({ source, error: String(error) })
      })
    return () => {
      controller.abort()
      if (url) URL.revokeObjectURL(url)
    }
  }, [html, preview, source])
  const current = output?.source === source ? output : null
  return (
    <div className="my-3 overflow-hidden rounded-md border">
      <div className="flex items-center justify-between bg-muted px-3 py-1.5 text-xs">
        <span>{html ? "HTML" : "PlantUML"}</span>
        <button
          type="button"
          aria-expanded={preview}
          onClick={() => setPreview(!preview)}
        >
          {t(preview ? "source" : "preview")}
        </button>
      </div>
      {!preview ? (
        <pre className="overflow-auto p-3">
          <code>{source}</code>
        </pre>
      ) : html ? (
        <iframe
          sandbox=""
          referrerPolicy="no-referrer"
          title={t("htmlPreview")}
          className="h-80 w-full border-0 bg-white"
          srcDoc={withSandboxCsp(source)}
        />
      ) : current?.url ? (
        // 浏览器本地生成的 blob SVG 直接交给图片解码器。
        // eslint-disable-next-line @next/next/no-img-element
        <img
          className="mx-auto max-w-full"
          src={current.url}
          alt={t("umlPreview")}
        />
      ) : (
        <p role="status" className="p-3 text-sm">
          {current?.error || t("loading")}
        </p>
      )}
    </div>
  )
}
