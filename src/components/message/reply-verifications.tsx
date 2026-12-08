import { useTranslations } from "next-intl"
import type { SideQuestionEntry } from "@/lib/side-question"

export function ReplyVerifications({
  entries,
}: {
  entries: SideQuestionEntry[]
}) {
  const t = useTranslations("ConversationFeatures")
  const side = useTranslations("SideQuestion")
  return (
    <div className="mt-2 grid gap-2" aria-live="polite">
      {entries.map((entry) => (
        <details
          key={entry.id}
          className="rounded-md border-l-2 border-primary/40 bg-muted/50 px-3 py-2 text-sm"
        >
          <summary className="cursor-pointer break-words font-medium">
            {t("verification")} ·{" "}
            {entry.status === "running"
              ? t("checkingSelection")
              : entry.status === "cancelled"
                ? side("cancelled")
                : entry.status === "failed"
                  ? t("checkFailed")
                  : entry.answer
                      ?.split(/\r?\n/)
                      .find((line) => line.trim())
                      ?.slice(0, 100) || t("checkDone")}
          </summary>
          <blockquote className="my-2 max-h-32 overflow-auto whitespace-pre-wrap break-words border-l pl-2 text-muted-foreground">
            {entry.question}
          </blockquote>
          {entry.answer && (
            <p className="whitespace-pre-wrap break-words">{entry.answer}</p>
          )}
          {entry.error && (
            <p
              role="alert"
              className="whitespace-pre-wrap break-words text-destructive"
            >
              {entry.error}
            </p>
          )}
          {entry.saveFailed && <p role="alert">{t("saveFailed")}</p>}
        </details>
      ))}
    </div>
  )
}
