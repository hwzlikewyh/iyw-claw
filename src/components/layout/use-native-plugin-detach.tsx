import { useEffect, useRef, useState } from "react"
import { Button } from "@/components/ui/button"
import { nativePluginWindowView } from "@/lib/native-plugin-window"
import type { PluginPanelTab } from "./use-plugin-panel-tabs"

export function useNativePluginDetach(
  detach: (tab: PluginPanelTab) => Promise<boolean>
) {
  const [tab, setTab] = useState<PluginPanelTab | null>(null)
  const pending = useRef<((confirmed: boolean) => void) | null>(null)
  useEffect(() => () => pending.current?.(false), [])
  const confirm = (value: boolean) => {
    pending.current?.(value)
    pending.current = null
    setTab(null)
  }
  const request = async (next: PluginPanelTab) => {
    if (nativePluginWindowView() && next.appKey === "app-editor-open-editor") {
      if (pending.current) return false
      const approved = new Promise<boolean>((resolve) => {
        pending.current = resolve
        setTab(next)
      })
      if (!(await approved)) return true
    }
    return detach(next)
  }
  return {
    request,
    dialog: tab && <DetachConfirmation tab={tab} confirm={confirm} />,
  }
}

function DetachConfirmation({
  tab,
  confirm,
}: {
  tab: PluginPanelTab
  confirm: (value: boolean) => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    ref.current?.showModal()
  }, [])
  return (
    <dialog
      ref={ref}
      aria-label="移出前保存作品"
      className="fixed inset-0 m-auto box-border max-h-[calc(100dvh-1rem)] w-[calc(100%-1rem)] max-w-sm overflow-auto rounded-lg border bg-background p-4 text-foreground shadow-lg backdrop:bg-black/40"
      onCancel={(event) => {
        event.preventDefault()
        event.stopPropagation()
        confirm(false)
      }}
    >
      <p className="text-sm leading-relaxed">
        请先保存 {tab.label}{" "}
        中的作品。独立窗口会重新打开编辑器，未保存的内容不会自动迁移。
      </p>
      <div className="mt-4 flex flex-wrap justify-end gap-2">
        <Button
          autoFocus
          size="sm"
          variant="outline"
          onClick={() => confirm(false)}
        >
          返回保存
        </Button>
        <Button size="sm" onClick={() => confirm(true)}>
          继续移出
        </Button>
      </div>
    </dialog>
  )
}
