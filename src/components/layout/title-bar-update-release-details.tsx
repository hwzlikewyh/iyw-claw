"use client"

import { useEffect, useState, type ReactNode } from "react"
import { Loader2, RefreshCw, ShieldAlert } from "lucide-react"
import { useLocale, useTranslations } from "next-intl"
import ReactMarkdown from "react-markdown"
import remarkGfm from "remark-gfm"

import { Button } from "@/components/ui/button"
import type { UpdateDetails } from "@/components/layout/title-bar-update-model"
import {
  getAppReleaseHistory,
  type AppReleaseHistoryItem,
} from "@/lib/app-release-history"
import { getAppUpdatePreferences, type AppUpdateInfo } from "@/lib/updater"
import { isDesktop, isRemoteDesktopMode } from "@/lib/transport"

type ReleaseHistoryState =
  | { status: "loading" }
  | { status: "error" }
  | { status: "ready"; items: AppReleaseHistoryItem[] }

const MAX_VISIBLE_RELEASES = 5

function useReleaseHistory() {
  const [attempt, setAttempt] = useState(0)
  const [history, setHistory] = useState<ReleaseHistoryState>({
    status: "loading",
  })

  useEffect(() => {
    let cancelled = false
    const channel =
      isDesktop() && !isRemoteDesktopMode()
        ? getAppUpdatePreferences()
        : Promise.resolve({ channel: "stable" as const })
    void channel
      .then((preferences) => getAppReleaseHistory(preferences.channel))
      .then(({ items }) => {
        if (!cancelled) setHistory({ status: "ready", items })
      })
      .catch((error) => {
        console.warn("[TitleBarUpdate] failed to load release history:", error)
        if (!cancelled) setHistory({ status: "error" })
      })
    return () => {
      cancelled = true
    }
  }, [attempt])

  const retry = () => {
    setHistory({ status: "loading" })
    setAttempt((value) => value + 1)
  }

  return { history, retry }
}

function normalizeVersion(version: string | null | undefined): string {
  return version?.trim().replace(/^[vV]/, "") ?? ""
}

function formatReleaseDate(value: string | null | undefined, locale: string) {
  if (!value) return null
  const date = new Date(value)
  if (!Number.isFinite(date.getTime())) return null
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium" }).format(date)
}

function ReleaseMarker({ children }: { children: ReactNode }) {
  return (
    <span className="rounded-sm border px-1.5 py-0.5 text-[11px] leading-4 text-muted-foreground">
      {children}
    </span>
  )
}

function ReleaseNoteRow({
  item,
  currentVersion,
  availableUpdate,
  index,
  locale,
}: {
  item: AppReleaseHistoryItem
  currentVersion: string
  availableUpdate: AppUpdateInfo | null
  index: number
  locale: string
}) {
  const t = useTranslations("SystemSettings")
  const isCurrent = normalizeVersion(item.version) === currentVersion
  const isAvailable =
    normalizeVersion(item.version) ===
    normalizeVersion(availableUpdate?.version)
  const date = formatReleaseDate(item.publishedAt, locale)

  return (
    <article className="space-y-2 px-1 py-3">
      <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <span className="font-mono text-sm font-medium text-foreground">
            v{normalizeVersion(item.version)}
          </span>
          {index === 0 ? (
            <ReleaseMarker>{t("releaseLatest")}</ReleaseMarker>
          ) : null}
          {isCurrent ? (
            <ReleaseMarker>{t("releaseCurrent")}</ReleaseMarker>
          ) : null}
          {isAvailable ? (
            <ReleaseMarker>{t("releaseAvailable")}</ReleaseMarker>
          ) : null}
          {isAvailable && availableUpdate?.updatePolicy === "required" ? (
            <span className="inline-flex items-center gap-1 text-xs text-destructive">
              <ShieldAlert className="size-3" />
              {t("requiredUpdate")}
            </span>
          ) : null}
        </div>
        {date ? (
          <time className="shrink-0 text-xs text-muted-foreground">{date}</time>
        ) : null}
      </div>
      {item.title ? (
        <p className="text-sm font-medium text-foreground/90">{item.title}</p>
      ) : null}
      <div className="text-xs leading-6 text-muted-foreground [&_a]:text-primary [&_a]:underline [&_li]:mb-1 [&_ol]:list-decimal [&_ol]:pl-5 [&_p]:mb-2 [&_ul]:list-disc [&_ul]:pl-5">
        {item.notes ? (
          <ReactMarkdown remarkPlugins={[remarkGfm]}>
            {item.notes}
          </ReactMarkdown>
        ) : (
          t("none")
        )}
      </div>
    </article>
  )
}

function ReleaseHistoryFallback({
  failed,
  retry,
  currentVersion,
  availableUpdate,
  locale,
}: {
  failed: boolean
  retry: () => void
  currentVersion: string
  availableUpdate: AppUpdateInfo | null
  locale: string
}) {
  const t = useTranslations("SystemSettings")
  const fallbackItem = availableUpdate?.body
    ? {
        version: availableUpdate.version,
        title: "",
        notes: availableUpdate.body,
        publishedAt: availableUpdate.date,
        channel: availableUpdate.channel ?? "stable",
      }
    : null
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2">
      <div className="flex shrink-0 items-center justify-between gap-3 text-sm text-muted-foreground">
        <span>
          {failed ? t("releaseHistoryLoadFailed") : t("releaseHistoryEmpty")}
        </span>
        {failed ? (
          <Button variant="outline" size="sm" onClick={retry}>
            <RefreshCw />
            {t("releaseHistoryRetry")}
          </Button>
        ) : null}
      </div>
      {fallbackItem ? (
        <div className="min-h-0 flex-1 overflow-y-auto border-y [scrollbar-width:none] [-ms-overflow-style:none] [&::-webkit-scrollbar]:hidden">
          <ReleaseNoteRow
            item={fallbackItem}
            currentVersion={currentVersion}
            availableUpdate={availableUpdate}
            index={0}
            locale={locale}
          />
        </div>
      ) : null}
    </div>
  )
}

function ReleaseHistoryBody({
  history,
  retry,
  currentVersion,
  availableUpdate,
  locale,
}: {
  history: ReleaseHistoryState
  retry: () => void
  currentVersion: string
  availableUpdate: AppUpdateInfo | null
  locale: string
}) {
  const t = useTranslations("SystemSettings")
  if (history.status === "loading") {
    return (
      <div
        role="status"
        className="flex min-h-20 flex-1 items-center justify-center gap-2 text-sm text-muted-foreground"
      >
        <Loader2 className="size-4 animate-spin" />
        {t("releaseHistoryLoading")}
      </div>
    )
  }
  if (history.status === "error" || history.items.length === 0) {
    return (
      <ReleaseHistoryFallback
        failed={history.status === "error"}
        retry={retry}
        currentVersion={currentVersion}
        availableUpdate={availableUpdate}
        locale={locale}
      />
    )
  }
  return (
    <div
      role="region"
      aria-label={t("releaseHistory")}
      className="min-h-0 flex-1 divide-y overflow-y-auto border-y [scrollbar-width:none] [-ms-overflow-style:none] [&::-webkit-scrollbar]:hidden"
    >
      {history.items.map((item, index) => (
        <ReleaseNoteRow
          key={`${item.channel}-${item.version}`}
          item={item}
          currentVersion={currentVersion}
          availableUpdate={availableUpdate}
          index={index}
          locale={locale}
        />
      ))}
    </div>
  )
}

export function TitleBarUpdateReleaseDetails({
  update,
  details,
}: {
  update: AppUpdateInfo | null
  details: UpdateDetails
}) {
  const t = useTranslations("SystemSettings")
  const locale = useLocale()
  const { history, retry } = useReleaseHistory()
  const visibleHistory =
    history.status === "ready"
      ? { ...history, items: history.items.slice(0, MAX_VISIBLE_RELEASES) }
      : history
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 border-t pt-3">
      <div className="flex shrink-0 items-center justify-between gap-3">
        <h3 className="text-sm font-medium">{t("releaseHistory")}</h3>
        {visibleHistory.status === "ready" ? (
          <span className="text-xs text-muted-foreground">
            {t("releaseCount", { count: visibleHistory.items.length })}
          </span>
        ) : null}
      </div>
      <ReleaseHistoryBody
        history={visibleHistory}
        retry={retry}
        currentVersion={normalizeVersion(details.currentVersion)}
        availableUpdate={update}
        locale={locale}
      />
      {details.runtime === "docker" ? (
        <p className="shrink-0 text-xs leading-5 text-muted-foreground">
          {t("dockerUpgradeHint")}
        </p>
      ) : null}
    </div>
  )
}
