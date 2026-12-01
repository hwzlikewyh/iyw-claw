"use client"

import { useCallback, useEffect, useState } from "react"
import { ExternalLink, RefreshCw, Share2 } from "lucide-react"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import {
  parseShareLocation,
  readShare,
  shareAction,
  shareFileURL,
} from "@/lib/conversation-share/client"
import type { ShareLocation, ShareRecord } from "@/lib/conversation-share/types"
import { ShareThread } from "./share-thread"
import { APP_NAME, APP_SCHEME } from "@/lib/brand"
import { stageSharedConversation } from "@/lib/conversation-share/prompt-draft"
import { isDesktop } from "@/lib/transport"

export function SharedConversationPage() {
  const [share, setShare] = useState<ShareRecord | null>(null)
  const [location, setLocation] = useState<ShareLocation | null>(null)
  const [error, setError] = useState("")
  const [revision, setRevision] = useState(0)
  useEffect(() => {
    const changed = () => {
      setShare(null)
      setError("")
      setRevision((value) => value + 1)
    }
    window.addEventListener("hashchange", changed)
    return () => window.removeEventListener("hashchange", changed)
  }, [])
  useEffect(() => {
    const controller = new AbortController()
    void (async () => {
      try {
        const target = parseShareLocation()
        await Promise.resolve()
        if (controller.signal.aborted) return
        setLocation(target)
        const value = await readShare(target, controller.signal)
        if (controller.signal.aborted) return
        if (isDesktop()) {
          const { apiBase } = await shareAction<{ apiBase: string }>(
            "configuration",
            {}
          )
          if (controller.signal.aborted) return
          if (target.apiBase === apiBase.replace(/\/$/, "")) {
            stageSharedConversation(value)
            window.location.replace("/workspace")
            return
          }
        }
        setShare(value)
      } catch (err) {
        if (!controller.signal.aborted)
          setError(err instanceof Error ? err.message : "分享链接无效")
      }
    })()
    return () => controller.abort()
  }, [revision])
  useShareValidity(share, location, () => {
    setShare(null)
    setError("分享已过期或被撤销")
  })
  return (
    <main className="h-dvh overflow-y-auto overscroll-contain bg-background text-foreground">
      <header className="sticky top-0 z-10 border-b bg-background px-4 py-3">
        <div className="mx-auto flex max-w-4xl flex-wrap items-center justify-between gap-3">
          <div className="min-w-0">
            <p className="text-xs text-muted-foreground">
              {APP_NAME} · 只读会话分享
            </p>
            <h1 className="truncate text-lg font-semibold">
              {share?.title || "会话分享"}
            </h1>
          </div>
          {share && location && (
            <div className="flex shrink-0 items-center gap-2">
              <Button
                variant="ghost"
                size="icon"
                aria-label="分享会话链接"
                title="分享会话链接"
                onClick={() => void shareConversationURL(share.title)}
              >
                <Share2 className="size-4" />
              </Button>
              {!isDesktop() && <OpenAssistant location={location} />}
            </div>
          )}
        </div>
      </header>
      {error ? (
        <div className="mx-auto max-w-4xl space-y-4 px-4 py-12">
          <p role="alert">{error}</p>
          <Button
            variant="outline"
            onClick={() => {
              setError("")
              setShare(null)
              setRevision((value) => value + 1)
            }}
          >
            <RefreshCw className="mr-2 size-4" />
            重试
          </Button>
        </div>
      ) : share && location ? (
        <>
          <p className="mx-auto max-w-4xl px-4 pt-4 text-xs text-muted-foreground">
            发布时的内容快照 ·{" "}
            {share.expiresAt
              ? `有效至 ${new Date(share.expiresAt).toLocaleString()}`
              : "长期有效"}
          </p>
          <ShareThread
            snapshot={share.snapshot}
            files={share.files}
            fileURL={(reference, download) =>
              shareFileURL(location, reference, download)
            }
          />
        </>
      ) : (
        <p
          role="status"
          className="py-12 text-center text-sm text-muted-foreground"
        >
          正在加载分享…
        </p>
      )}
    </main>
  )
}

async function shareConversationURL(title: string) {
  const share = { title: title || "会话分享", url: window.location.href }
  try {
    if (navigator.share) await navigator.share(share)
    else {
      await navigator.clipboard.writeText(share.url)
      toast("分享链接已复制")
    }
  } catch (error) {
    if (!(error instanceof Error) || error.name !== "AbortError")
      toast.error("分享失败")
  }
}

function OpenAssistant({ location }: { location: ShareLocation }) {
  const [attempted, setAttempted] = useState(false)
  const open = () => {
    const link = new URL(`${APP_SCHEME}://share`)
    link.hash = new URLSearchParams({
      token: location.token,
      api: location.apiBase,
    }).toString()
    window.location.assign(link.toString())
    setAttempted(true)
  }
  return (
    <div className="space-y-1 text-right">
      <Button onClick={open}>
        <ExternalLink className="mr-2 size-4" />
        一键打开{APP_NAME}
      </Button>
      {attempted && (
        <p role="status" className="max-w-64 text-xs text-muted-foreground">
          如未打开，请确认已安装新版{APP_NAME}
          并允许浏览器唤起；仍可在此网页阅读。
        </p>
      )}
    </div>
  )
}

function useShareValidity(
  share: ShareRecord | null,
  location: ShareLocation | null,
  invalidate: () => void
) {
  const check = useCallback(() => {
    if (!share || !location) return
    if (share.expiresAt && Date.parse(share.expiresAt) <= Date.now()) {
      invalidate()
      return
    }
    const controller = new AbortController()
    void readShare(location, controller.signal).catch((err) => {
      if (/失效|不存在|过期/.test(err.message)) invalidate()
    })
    return () => controller.abort()
  }, [share, location, invalidate])
  useEffect(() => {
    if (!share || !location) return
    const onVisible = () => {
      if (document.visibilityState === "visible") check()
    }
    const timer = window.setInterval(check, 30_000)
    document.addEventListener("visibilitychange", onVisible)
    return () => {
      clearInterval(timer)
      document.removeEventListener("visibilitychange", onVisible)
    }
  }, [share, location, check])
}
