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

function isVersionHeading(value: string, version: string) {
  const title = value
    .trim()
    .replace(/^#{1,6}\s+/, "")
    .replace(/^chore\(release\):\s*/i, "")
  return normalizeVersion(title) === normalizeVersion(version)
}

export function ReleaseNotes({
  text,
  version,
}: {
  text: string
  version: string
}) {
  const t = useTranslations("SystemSettings")
  const lines = text.trim().split(/\r?\n/)
  if (isVersionHeading(lines[0], version)) lines.shift()
  const notes = lines.join("\n").trim()
  return (
    <div className="min-w-0 overflow-x-auto text-[13px] leading-6 text-muted-foreground [overflow-wrap:anywhere] [&_a]:text-primary [&_a]:underline [&_h2]:font-medium [&_h3]:font-medium [&_li]:mb-1 [&_ol]:list-decimal [&_ol]:pl-5 [&_p]:mb-2 [&_pre]:overflow-auto [&_ul]:list-disc [&_ul]:pl-5">
      {notes ? (
        <ReactMarkdown
          remarkPlugins={[remarkGfm]}
          skipHtml
          disallowedElements={["img"]}
        >
          {notes}
        </ReactMarkdown>
      ) : (
        t("none")
      )}
    </div>
  )
}

type HistoryProps = { update: AppUpdateInfo | null; details: UpdateDetails }
type RowProps = HistoryProps & {
  item: AppReleaseHistoryItem
  index: number
  expanded: boolean
}
function ReleaseNoteRow({ item, details, update, index, expanded }: RowProps) {
  const t = useTranslations("SystemSettings")
  const locale = useLocale()
  const version = normalizeVersion(item.version)
  const isAvailable = version === normalizeVersion(update?.version)
  const date = formatReleaseDate(item.publishedAt, locale)
  const title = item.title?.trim()
  return (
    <details open={expanded} className="min-w-0 space-y-2 px-1 py-3">
      <summary className="cursor-pointer text-sm">
        <span className="ml-1 inline-flex max-w-[94%] flex-wrap items-center gap-2 align-middle">
          <span className="font-medium tabular-nums text-foreground">
            v{version}
          </span>
          {index === 0 && <ReleaseMarker>{t("releaseLatest")}</ReleaseMarker>}
          {version === normalizeVersion(details.currentVersion) && (
            <ReleaseMarker>{t("releaseCurrent")}</ReleaseMarker>
          )}
          {isAvailable && (
            <ReleaseMarker>{t("releaseAvailable")}</ReleaseMarker>
          )}
          {isAvailable && update?.updatePolicy === "required" && (
            <span className="inline-flex items-center gap-1 text-xs text-destructive">
              <ShieldAlert className="size-3" />
              {t("requiredUpdate")}
            </span>
          )}
          {date && (
            <time className="text-xs text-muted-foreground">{date}</time>
          )}
        </span>
      </summary>
      {title &&
        !isVersionHeading(title, version) &&
        !/^chore\(release\):/i.test(title) && (
          <p className="text-sm font-medium [overflow-wrap:anywhere]">
            {title}
          </p>
        )}
      <ReleaseNotes text={item.notes ?? ""} version={item.version} />
    </details>
  )
}

export function TitleBarUpdateReleaseDetails(props: HistoryProps) {
  const { update } = props
  const t = useTranslations("SystemSettings")
  const { history, retry } = useReleaseHistory()
  if (history.status === "loading")
    return (
      <div
        role="status"
        className="flex min-h-24 items-center justify-center gap-2 text-sm text-muted-foreground"
      >
        <Loader2 className="size-4 animate-spin" />
        {t("releaseHistoryLoading")}
      </div>
    )
  const items =
    history.status === "ready"
      ? history.items.slice(0, MAX_VISIBLE_RELEASES)
      : []
  const selected = items.findIndex(
    (item) =>
      normalizeVersion(item.version) === normalizeVersion(update?.version)
  )
  return (
    <section aria-label={t("releaseHistory")} className="min-w-0 divide-y">
      {!items.length && (
        <div className="flex items-center justify-between gap-2 pb-3 text-sm text-muted-foreground">
          {history.status === "error"
            ? t("releaseHistoryLoadFailed")
            : t("releaseHistoryEmpty")}
          {history.status === "error" && (
            <Button variant="outline" size="sm" onClick={retry}>
              <RefreshCw />
              {t("releaseHistoryRetry")}
            </Button>
          )}
        </div>
      )}
      {!items.length && update?.body && (
        <section className="space-y-2 py-3">
          <h3 className="text-sm font-medium">
            v{normalizeVersion(update.version)}
          </h3>
          <ReleaseNotes text={update.body} version={update.version} />
        </section>
      )}
      {items.map((item, index) => (
        <ReleaseNoteRow
          {...props}
          key={item.channel + ":" + item.version}
          item={item}
          index={index}
          expanded={index === Math.max(0, selected)}
        />
      ))}
    </section>
  )
}
