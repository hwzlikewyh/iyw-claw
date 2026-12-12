"use client"

import { useEffect, useRef, useState, type FormEvent } from "react"
import { useTranslations } from "next-intl"
import { Loader2, MessageCircleQuestionMark, X } from "lucide-react"
import type { useSideQuestion } from "@/hooks/use-side-question"
import { Button } from "@/components/ui/button"

export function SideQuestionPanel({
  side,
  onPromote,
  promoteDisabled = false,
}: {
  side: ReturnType<typeof useSideQuestion>
  onPromote: (text: string) => void
  promoteDisabled?: boolean
}) {
  const t = useTranslations("SideQuestion")
  const features = useTranslations("ConversationFeatures")
  const inputRef = useRef<HTMLTextAreaElement>(null)
  const [drafts, setDrafts] = useState<Record<string, string>>({})
  const threadKey = side.thread ?? ""
  const draft = drafts[threadKey] ?? ""
  const setDraft = (value: string) =>
    setDrafts((current) => ({ ...current, [threadKey]: value }))
  useEffect(() => {
    if (side.open) inputRef.current?.focus()
  }, [side.open, side.thread])

  function submit(event: FormEvent) {
    event.preventDefault()
    const question = side.quote
      ? features("quotedQuestion", {
          quote: side.quote,
          question: draft.trim(),
        })
      : draft.trim()
    if (
      draft.trim() &&
      side.ask(question, side.quote || side.thread ? "discussion" : undefined)
    ) {
      // 首轮侧问可能刚获得 thread id；清除实际提交的草稿。
      setDraft("")
      side.setQuote("")
    }
  }
  const shownEntries = side.entries.filter(entry => !entry.source && (!side.thread || side.thread === entry.thread))
  if (!side.open) return null
  return (
    <aside
      aria-label={t("title")}
      className="flex h-full min-h-0 w-80 max-w-full shrink-0 flex-col border-l bg-background max-md:absolute max-md:inset-y-0 max-md:right-0 max-md:z-30 max-md:shadow-md"
    >
      <header className="flex items-center justify-between border-b px-4 py-3">
        <div>
          <h2 className="flex items-center gap-1.5 text-sm font-semibold">
            <MessageCircleQuestionMark
              className="size-4 text-muted-foreground"
              aria-hidden="true"
            />
            {t("title")}
          </h2>
          <p className="text-xs text-muted-foreground">{t("independent")}</p>
        </div>
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label={t("close")}
          onClick={() => side.setOpen(false)}
        >
          <X className="h-4 w-4" />
        </Button>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-4">
        <p className="mb-4 text-xs text-muted-foreground">{t("context")}</p>
        {!side.capability?.supported && (
          <p role="status" className="text-sm text-muted-foreground">
            {t("unavailable")}
          </p>
        )}
        {side.error && (
          <p
            role="alert"
            className="mb-3 whitespace-pre-wrap break-words text-xs text-destructive"
          >
            {side.error === "saveFailed" || side.error === "questionTooLong"
              ? features(side.error)
              : side.error}
          </p>
        )}
        {shownEntries.map((entry) => (
          <section key={entry.id} className="mb-5 border-b pb-4">
            <h3 className="mb-2 text-xs font-medium">
              {features(
                entry.purpose === "verification" ? "verification" : "discussion"
              )}
            </h3>
            <p className="rounded-lg bg-muted p-3 text-sm whitespace-pre-wrap break-words">
              {entry.question}
            </p>
            <div
              className="mt-3 whitespace-pre-wrap break-words text-sm"
              aria-live="polite"
            >
              {entry.status === "running" && (
                <span className="flex items-center gap-2">
                  <Loader2 className="h-3 w-3 animate-spin" />
                  {t("running")}
                </span>
              )}
              {entry.status === "cancelled" && (
                <span className="text-muted-foreground">{t("cancelled")}</span>
              )}
              {entry.status === "failed" && (
                <span className="text-destructive">
                  {entry.error ?? t("failed")}
                </span>
              )}
              {entry.answer}
            </div>
            {entry.thread && entry.answer && (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={side.running}
                aria-pressed={side.thread === entry.thread}
                onClick={() => {
                  side.setQuote("")
                  side.setThread(entry.thread!)
                  inputRef.current?.focus()
                }}
              >
                {features(
                  side.thread === entry.thread ? "following" : "followThread"
                )}
              </Button>
            )}
            {entry.answer && (
              <Button
                variant="ghost"
                size="sm"
                className="mt-2"
                disabled={promoteDisabled}
                title={promoteDisabled ? t("promoteEditing") : undefined}
                onClick={() =>
                  onPromote(
                    t("quote", {
                      question: entry.question,
                      answer: entry.answer!,
                    })
                  )
                }
              >
                {t("promote")}
              </Button>
            )}
          </section>
        ))}
      </div>
      <form className="border-t p-3" onSubmit={submit}>
        {side.quote && (
          <blockquote className="mb-2 max-h-28 overflow-auto border-l-2 pl-2 text-xs">
            {side.quote}
            <button
              type="button"
              className="ml-2 underline"
              onClick={() => side.setQuote("")}
            >
              {features("removeQuote")}
            </button>
          </blockquote>
        )}
        <textarea
          ref={inputRef}
          aria-label={t("question")}
          placeholder={t("placeholder")}
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
          className="min-h-20 w-full resize-y rounded-md border bg-background p-2 text-sm"
        />
        <div className="mt-2 flex items-center justify-between gap-2">
          <span className="text-[11px] text-muted-foreground">
            {features("retention")}
          </span>
          {side.running ? (
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={() => void side.cancel()}
            >
              {t("stop")}
            </Button>
          ) : (
            <Button
              type="submit"
              size="sm"
              disabled={!side.capability?.supported || !draft.trim()}
            >
              {t("ask")}
            </Button>
          )}
        </div>
      </form>
    </aside>
  )
}
