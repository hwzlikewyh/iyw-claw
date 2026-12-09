"use client"

import { brandVisible } from "@/lib/brand-visibility"
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react"
import { browserApi } from "@/lib/browser-api"
import {
  normalizeBrowserError as normalizeError,
  startBrowserRuntime,
} from "@/lib/browser-startup"
import { closeHiddenBrowserWindow } from "@/lib/browser-window-visibility"
import type {
  BrowserErrorEnvelope,
  BrowserStateSnapshot,
} from "@/lib/browser-types"
import { isDesktop } from "@/lib/platform"
import {
  readBrowserVisibility,
  useBrowserVisibility,
} from "@/hooks/use-browser-visibility"
import { useBrowserWindowRequests } from "@/hooks/use-browser-window-requests"
import { getShellTransport } from "@/lib/transport"

const ACTIVE_POLL_INTERVAL_MS = 2_000
const IDLE_POLL_INTERVAL_MS = 10_000
const DETACHED_HOST_TIMEOUT_MS = 10_000

interface BrowserContextValue {
  isOpen: boolean
  state: BrowserStateSnapshot | null
  error: BrowserErrorEnvelope | null
  busy: boolean
  openBrowser: () => Promise<void>
  closeBrowser: () => Promise<void>
  toggleBrowser: () => Promise<void>
  refresh: () => Promise<BrowserStateSnapshot | null>
  acceptState: (state: BrowserStateSnapshot) => void
  run: (operation: () => Promise<BrowserStateSnapshot>) => Promise<void>
  detachTab: (tabId: string, sourceHostId?: string) => Promise<void>
}

const BrowserContext = createContext<BrowserContextValue | null>(null)

export function BrowserProvider({
  children,
  defaultOpen = false,
  autoOpenUserActionWindow = true,
}: {
  children: React.ReactNode
  defaultOpen?: boolean
  autoOpenUserActionWindow?: boolean
}) {
  const visible = useBrowserVisibility()
  const [open, setOpen] = useState(defaultOpen)
  const isOpen = visible && open
  const allowWindowRequests = visible && autoOpenUserActionWindow
  const [state, setState] = useState<BrowserStateSnapshot | null>(null)
  const [error, setError] = useState<BrowserErrorEnvelope | null>(null)
  const [busy, setBusy] = useState(false)
  const mountedRef = useRef(true)
  const startingRef = useRef(false)
  const acceptedRevisionRef = useRef(0)
  const refreshPromiseRef = useRef<Promise<BrowserStateSnapshot | null> | null>(
    null
  )

  const acceptState = useCallback((next: BrowserStateSnapshot) => {
    if (!mountedRef.current || next.stateRevision < acceptedRevisionRef.current)
      return
    acceptedRevisionRef.current = next.stateRevision
    // 状态轮询和心跳不能抹掉命令失败；下一次主动操作才清除错误。
    setState(next)
  }, [])

  const refresh = useCallback(async () => {
    if (!isDesktop() || !readBrowserVisibility()) return null
    if (refreshPromiseRef.current) return refreshPromiseRef.current
    const request = browserApi
      .state()
      .then((next) => {
        acceptState(next)
        return next
      })
      .catch((cause) => {
        if (mountedRef.current) setError(normalizeError(cause))
        return null
      })
      .finally(() => {
        if (refreshPromiseRef.current === request) {
          refreshPromiseRef.current = null
        }
      })
    refreshPromiseRef.current = request
    return request
  }, [acceptState])

  const browserBusy =
    isOpen ||
    state?.runtime.status === "starting" ||
    state?.runtime.status === "recovering" ||
    state?.runtime.status === "stopping" ||
    state?.tabs.some((tab) =>
      ["agent_running", "agent_waiting", "user_active", "user_held"].includes(
        tab.controlStatus
      )
    ) ||
    !!state?.dialogs.length ||
    !!state?.fileChoosers.length ||
    !!state?.downloads.some((download) => download.status === "in_progress") ||
    !!state?.userActionRequests.length ||
    !!state?.windowOpenRequests.length ||
    !!state?.windowCloseRequests.length

  const run = useCallback(
    async (operation: () => Promise<BrowserStateSnapshot>) => {
      setBusy(true)
      setError(null)
      try {
        acceptState(await operation())
      } catch (cause) {
        setError(normalizeError(cause))
      } finally {
        if (mountedRef.current) setBusy(false)
      }
    },
    [acceptState]
  )

  const openBrowser = useCallback(async () => {
    if (!brandVisible("browser") || !readBrowserVisibility()) return
    setOpen(true)
    if (startingRef.current) return
    setError(null)
    if (!isDesktop()) return
    startingRef.current = true
    setBusy(true)
    try {
      acceptState(await startBrowserRuntime())
    } catch (cause) {
      setError(normalizeError(cause))
    } finally {
      startingRef.current = false
      if (mountedRef.current) setBusy(false)
    }
  }, [acceptState])

  const closeBrowser = useCallback(async () => {
    setOpen(false)
    setError(null)
    setBusy(false)
  }, [])
  const toggleBrowser = useCallback(async () => {
    if (isOpen) await closeBrowser()
    else await openBrowser()
  }, [closeBrowser, isOpen, openBrowser])

  const detachTab = useCallback(
    async (tabId: string, sourceHostId?: string) => {
      if (!brandVisible("browser") || !readBrowserVisibility()) return
      setBusy(true)
      setError(null)
      let label: string | null = null
      const sourceIsDocked = state?.hosts.some(
        (host) => host.hostId === sourceHostId && host.kind === "docked"
      )
      try {
        label = await browserApi.createWindow()
        const host = await waitForHost(label, refresh)
        if (!readBrowserVisibility()) throw new Error("Browser is hidden")
        await browserApi.beginClaim(tabId, sourceHostId, host.hostId, 0)
        await waitForTabHost(tabId, host.hostId, refresh)
        if (sourceIsDocked) setOpen(false)
      } catch (cause) {
        if (label) await closeHiddenBrowserWindow(label).catch(() => {})
        setError(normalizeError(cause))
        throw cause
      } finally {
        if (mountedRef.current) setBusy(false)
      }
    },
    [refresh, state?.hosts]
  )

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
    }
  }, [])

  useEffect(() => {
    if (!readBrowserVisibility()) void closeBrowser()
    else void refresh()
  }, [closeBrowser, refresh, visible])

  useEffect(() => {
    if (!isDesktop()) return
    let disposed = false
    let stop: (() => void) | undefined
    void getShellTransport()
      .subscribe("browser://engine-settings-changed", () => void refresh())
      .then((unsubscribe) => {
        if (disposed) unsubscribe()
        else stop = unsubscribe
      })
      .catch((error) =>
        console.warn("[Browser] engine setting subscription failed", error)
      )
    return () => {
      disposed = true
      stop?.()
    }
  }, [refresh])

  useEffect(() => {
    if ((!isOpen && !allowWindowRequests) || !isDesktop()) return
    let cancelled = false
    let polling = false
    let timer: number | null = null
    const schedule = () => {
      if (cancelled || document.visibilityState !== "visible") return
      const delay = browserBusy
        ? ACTIVE_POLL_INTERVAL_MS
        : IDLE_POLL_INTERVAL_MS
      timer = window.setTimeout(poll, delay)
    }
    const poll = async () => {
      timer = null
      if (cancelled || polling || document.visibilityState !== "visible") return
      polling = true
      await refresh()
      polling = false
      schedule()
    }
    const handleVisibilityChange = () => {
      if (timer !== null) window.clearTimeout(timer)
      timer = null
      if (document.visibilityState === "visible") void poll()
    }
    document.addEventListener("visibilitychange", handleVisibilityChange)
    schedule()
    return () => {
      cancelled = true
      if (timer !== null) window.clearTimeout(timer)
      document.removeEventListener("visibilitychange", handleVisibilityChange)
    }
  }, [allowWindowRequests, browserBusy, isOpen, refresh])

  useBrowserWindowRequests({
    enabled: allowWindowRequests,
    state,
    acceptState,
    detachTab,
  })

  const value = useMemo<BrowserContextValue>(
    () => ({
      isOpen,
      state,
      error,
      busy,
      openBrowser,
      closeBrowser,
      toggleBrowser,
      refresh,
      acceptState,
      run,
      detachTab,
    }),
    [
      isOpen,
      state,
      error,
      busy,
      openBrowser,
      closeBrowser,
      toggleBrowser,
      refresh,
      acceptState,
      run,
      detachTab,
    ]
  )

  return (
    <BrowserContext.Provider value={value}>{children}</BrowserContext.Provider>
  )
}

export function useBrowser() {
  const value = useContext(BrowserContext)
  if (!value) throw new Error("useBrowser must be used within BrowserProvider")
  return value
}

export async function waitForHost(
  windowLabel: string,
  refresh: () => Promise<BrowserStateSnapshot | null>
) {
  const deadline = Date.now() + DETACHED_HOST_TIMEOUT_MS
  while (Date.now() < deadline) {
    if (!readBrowserVisibility()) throw new Error("Browser is hidden")
    const state = await refresh()
    const host = state?.hosts.find((item) => item.windowLabel === windowLabel)
    if (host) return host
    await new Promise((resolve) => window.setTimeout(resolve, 100))
  }
  throw new Error("Detached browser window did not register")
}

async function waitForTabHost(
  tabId: string,
  hostId: string,
  refresh: () => Promise<BrowserStateSnapshot | null>
) {
  const deadline = Date.now() + DETACHED_HOST_TIMEOUT_MS
  while (Date.now() < deadline) {
    if (!readBrowserVisibility()) throw new Error("Browser is hidden")
    const state = await refresh()
    const tab = state?.tabs.find((item) => item.browserTabId === tabId)
    if (tab?.hostId === hostId) return
    await new Promise((resolve) => window.setTimeout(resolve, 100))
  }
  throw new Error("Detached browser tab did not migrate")
}
