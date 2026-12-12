import type { KeyboardEvent, ReactNode } from "react"
import { useTranslations } from "next-intl"

interface Props {
  children: ReactNode
  text: string
  shortcut: string
  onAccept: () => void
  onDismiss?: () => void
}

export function PromptPrediction({
  children,
  text,
  shortcut,
  onAccept,
  onDismiss,
}: Props) {
  const t = useTranslations("Folder.chat.messageInput")
  function onKeyDown(event: KeyboardEvent) {
    if (
      !text ||
      event.nativeEvent.isComposing ||
      event.nativeEvent.keyCode === 229 ||
      event.ctrlKey ||
      event.altKey ||
      event.shiftKey ||
      event.metaKey ||
      !(
        event.target instanceof Element &&
        event.target.closest('[contenteditable="true"]')
      )
    )
      return
    if (event.key !== "Tab" && event.key !== "Escape") return
    event.preventDefault()
    if (event.key === "Tab") onAccept()
    else onDismiss?.()
  }

  return (
    <div
      className="relative grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)] grid-rows-[minmax(0,1fr)] [&>*]:col-start-1 [&>*]:row-start-1 data-[prediction=true]:[&_.is-editor-empty]:before:invisible"
      data-prediction={!!text}
      onCompositionStartCapture={() => {
        if (text) onDismiss?.()
      }}
      onKeyDownCapture={onKeyDown}
    >
      {children}
      {text && (
        <button
          type="button"
          tabIndex={-1}
          onMouseDown={(event) => event.preventDefault()}
          onClick={onAccept}
          title={t("predictionHint", { shortcut })}
          className="relative z-[1] mx-3 my-2 max-h-28 min-w-0 max-w-[calc(100%-1.5rem)] justify-self-start self-start overflow-auto whitespace-pre-wrap break-words text-start text-base text-muted-foreground md:text-sm"
        >
          {text}{" "}
          <span aria-hidden="true" className="whitespace-nowrap text-xs">
            {t("predictionKeys", { shortcut })}
          </span>
        </button>
      )}
    </div>
  )
}
