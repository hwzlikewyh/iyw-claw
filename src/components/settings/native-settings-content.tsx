"use client"

import { useEffect, useRef, type ReactNode } from "react"
import { useTheme } from "next-themes"
import { AppToaster } from "@/components/ui/app-toaster"

function notify(view: string, action: string, mode?: string) {
  const host = window as Window & {
    ipc?: { postMessage: (message: string) => void }
  }
  host.ipc?.postMessage(JSON.stringify({ view, action, mode }))
}

export function NativeSettingsContent({
  children,
  view,
}: {
  children: ReactNode
  view: string
}) {
  const { theme } = useTheme()
  const previous = useRef(theme)
  useEffect(() => {
    if (previous.current && theme && theme !== previous.current)
      notify(view, "theme", theme)
    previous.current = theme
  }, [theme, view])
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (
        event.key === "Escape" &&
        !event.repeat &&
        !event.defaultPrevented &&
        !event.isComposing &&
        !document.querySelector(
          '[role="dialog"],[role="alertdialog"],[role="listbox"],[role="menu"]'
        )
      ) {
        notify(view, "close")
      }
    }
    window.addEventListener("keydown", onKey)
    return () => window.removeEventListener("keydown", onKey)
  }, [view])
  return (
    <main className="fixed inset-0 overflow-hidden bg-background text-foreground">
      {children}
      <AppToaster />
    </main>
  )
}
