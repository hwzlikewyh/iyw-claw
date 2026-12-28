"use client"

import { useCallback, useEffect, useRef } from "react"
import { appendAuthOutput, pickAuthorizationUrl } from "@/lib/connector-cli-auth"
import { TerminalView } from "./terminal-view"

const OUTPUT_SETTLE_MS = 180
const START_TIMEOUT_MS = 50_000
const STARTED = "gpui-connector-started"

type Host = Window & { ipc?: { postMessage: (value: string) => void } }

// 仅终端字符面复用项目的 xterm。登录对象和进程生命周期由原生弹窗持有。
function useTerminalHost(view: string) {
  const send = useCallback((action: string, url?: string) => {
    const host = window as Host
    host.ipc?.postMessage(JSON.stringify({ view, action, url }))
  }, [view])
  const pending = useRef<(() => void) | null>(null)
  const ready = useCallback(() => new Promise<void>((resolve, reject) => {
    // TerminalView 在订阅输出与退出事件之后才调用此函数。
    const finish = () => {
      window.clearTimeout(timeout)
      window.removeEventListener(STARTED, started)
      pending.current = null
    }
    const started = () => {
      finish()
      resolve()
    }
    const timeout = window.setTimeout(() => {
      finish()
      reject(new Error("连接器登录启动超时"))
    }, START_TIMEOUT_MS)
    pending.current = finish
    window.addEventListener(STARTED, started, { once: true })
    send("ready")
  }), [send])
  useEffect(() => {
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.isComposing) return
      event.preventDefault()
      event.stopPropagation()
      send("close")
    }
    window.addEventListener("keydown", escape, true)
    return () => {
      window.removeEventListener("keydown", escape, true)
      pending.current?.()
    }
  }, [send])
  return { ready, send }
}

export function NativeConnectorTerminal({ view }: { view: string }) {
  const { ready, send } = useTerminalHost(view)
  const buffer = useRef("")
  const timer = useRef<number | undefined>(undefined)
  const last = useRef("")
  const flush = useCallback(() => {
    const url = pickAuthorizationUrl(buffer.current)
    if (!url || last.current === url) return
    last.current = url
    send("authorize", url)
  }, [send])
  const output = useCallback((chunk: string) => {
    buffer.current = appendAuthOutput(buffer.current, chunk)
    window.clearTimeout(timer.current)
    timer.current = window.setTimeout(flush, OUTPUT_SETTLE_MS)
  }, [flush])
  const exit = useCallback(() => {
    window.clearTimeout(timer.current)
    flush()
    send("exit")
  }, [flush, send])
  useEffect(() => () => window.clearTimeout(timer.current), [])
  return (
    <div className="fixed inset-0 overflow-hidden bg-background">
      <TerminalView
        terminalId={`mcp-cli-${view}`}
        workingDir=""
        isActive
        isVisible
        spawnProcess={ready}
        onOutput={output}
        onProcessExited={exit}
        onProcessError={() => send("error")}
      />
    </div>
  )
}
