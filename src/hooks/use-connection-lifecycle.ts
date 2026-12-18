"use client"

import { useCallback, useEffect, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import {
  useAcpActions,
  useConnectionStore,
} from "@/contexts/acp-connections-context"
import { useTaskContext } from "@/contexts/task-context"
import { useConnection, type UseConnectionReturn } from "@/hooks/use-connection"
import { SessionWriterBusyError, TurnBusyError } from "@/lib/turn-busy"
import {
  SendPreflightTimeout,
  waitForSendPreflight,
} from "@/lib/send-preflight"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import type { AgentType, PromptDraft } from "@/lib/types"

export function shouldDisconnectOnUnmount(args: {
  status: string | null
  isViewer: boolean
  backgroundOutstanding: number
  backgroundUncertain: boolean
  transientUnmount?: boolean
}): boolean {
  if (args.transientUnmount) return false
  if (args.isViewer) return true
  return (
    args.status !== "prompting" &&
    args.backgroundOutstanding === 0 &&
    !args.backgroundUncertain
  )
}

interface UseConnectionLifecycleOptions {
  contextKey: string
  agentType: AgentType
  isActive: boolean
  /** 手动重连只检查会话是否就绪，不受分屏焦点限制。 */
  canConnect?: boolean
  workingDir?: string
  sessionId?: string
  /**
   * Persisted conversation id (when known). Passed to `connect()` so it can
   * discover and attach to a live connection another client already owns
   * (cross-client viewing) instead of always spawning a fresh agent.
   */
  conversationId?: number
  attachOnlyOnActivate?: boolean
  /** Keep the shared connection alive while a split-group move reparents a view. */
  isTransientUnmount?: () => boolean
  /** Hide connection progress while a caller performs a background reconnect. */
  silentReconnect?: boolean
  /** 当前对话草稿的选择优先于 Agent 默认偏好。 */
  preferredConfigValues?: Record<string, string>
}

export interface UseConnectionLifecycleReturn {
  conn: UseConnectionReturn
  modeLoading: boolean
  configOptionsLoading: boolean
  selectorsLoading: boolean
  autoConnectError: string | null
  ensureConnected: () => Promise<void>
  reconnect: () => Promise<void>
  handleFocus: () => void
  handleSend: (
    draft: PromptDraft,
    modeId?: string | null,
    opts?: {
      folderId?: number | null
      conversationId?: number | null
      clientMessageId?: string | null
      /**
       * Called when the backend rejected the send because a turn was already
       * in flight (a second, concurrent prompt). The caller re-queues the
       * draft instead of treating it as an error.
       */
      onTurnInProgress?: () => void
      onModeError?: (error: unknown, previousModeId: string | null) => void
      onError?: (error: unknown) => void
    }
  ) => Promise<boolean>
  handleSetConfigOption: (configId: string, valueId: string) => Promise<void>
  handleCancel: () => void
  handleRespondPermission: (
    requestId: string,
    optionId: string
  ) => Promise<void>
}

function normalizeErrorMessage(error: unknown): string {
  if (error instanceof Error) return error.message
  return String(error)
}

function isExpectedConnectError(error: unknown): boolean {
  if (!error || typeof error !== "object") return false
  return (error as { alerted?: unknown }).alerted === true
}

const AUTO_RECONNECT_BASE_DELAY_MS = 1_000
const AUTO_RECONNECT_MAX_DELAY_MS = 30_000
const AUTO_RECONNECT_MAX_EXPONENT = 5
// 内核已等待当前写入者释放。只为重新发现可复用的连接做两次短重试。
const WRITER_RETRY_DELAYS_MS = [100, 300] as const

function autoReconnectDelay(attempt: number): number {
  const exponent = Math.min(attempt - 1, AUTO_RECONNECT_MAX_EXPONENT)
  return Math.min(
    AUTO_RECONNECT_BASE_DELAY_MS * 2 ** exponent,
    AUTO_RECONNECT_MAX_DELAY_MS
  )
}

export function useConnectionLifecycle({
  contextKey,
  agentType,
  isActive,
  canConnect = isActive,
  workingDir,
  sessionId,
  conversationId,
  attachOnlyOnActivate = false,
  isTransientUnmount,
  silentReconnect = false,
  preferredConfigValues,
}: UseConnectionLifecycleOptions): UseConnectionLifecycleReturn {
  const t = useTranslations("Folder.chat.connectionLifecycle")
  const { setActiveKey, touchActivity } = useAcpActions()
  const connectionStore = useConnectionStore()
  const { addTask, updateTask, removeTask } = useTaskContext()
  const conn = useConnection(contextKey)

  // Destructure stable callbacks (depend only on actions + contextKey)
  // vs. volatile derived state (status, modes, etc.)
  const {
    status,
    selectorsReady,
    connect: connConnect,
    disconnect: connDisconnect,
    sendPrompt,
    setMode: connSetMode,
    setConfigOption: connSetConfigOption,
    cancel: connCancel,
    respondPermission: connRespondPermission,
    modes,
    configOptions,
    hasCachedSelectors,
  } = conn
  const isInteractiveStatus = status === "connected" || status === "prompting"
  const hasSelectorsData = modes !== null || configOptions !== null
  const effectiveSelectorsReady = selectorsReady || hasSelectorsData
  const selectorTaskIdRef = useRef<string | null>(null)
  // Visual-only loading indicators for selector chips.
  // Skip loading indicators when we have cached selectors — even if the
  // cache contains no modes/configOptions (the agent simply doesn't have
  // them), we already know what to show and don't need a loading state.
  const modeLoading =
    !hasCachedSelectors &&
    (status === "connecting" ||
      (isInteractiveStatus && !effectiveSelectorsReady))
  const configOptionsLoading =
    !hasCachedSelectors &&
    (status === "connecting" ||
      (isInteractiveStatus && !effectiveSelectorsReady))
  // Gate for send button: block until the backend session is fully
  // initialized (selectorsReady from the real backend event, not cache).
  const selectorsLoading = isInteractiveStatus && !selectorsReady
  const [lastAutoConnectError, setLastAutoConnectError] = useState<{
    contextKey: string
    agentType: AgentType
    message: string
  } | null>(null)

  // Refs for auto-connect effect, which intentionally avoids volatile
  // dependencies to prevent reconnect loops. Synced via useEffect —
  // effects run in declaration order, so these are current before
  // the auto-connect effect reads them.
  const statusRef = useRef(status)
  useEffect(() => {
    statusRef.current = status
  }, [status])
  const isActiveRef = useRef(isActive)
  useEffect(() => {
    isActiveRef.current = isActive
    return () => {
      isActiveRef.current = false
    }
  }, [isActive])
  const workingDirRef = useRef(workingDir)
  useEffect(() => {
    workingDirRef.current = workingDir
  }, [workingDir])
  const agentTypeRef = useRef(agentType)
  useEffect(() => {
    agentTypeRef.current = agentType
  }, [agentType])
  const attachOnlyRef = useRef(attachOnlyOnActivate)
  useEffect(() => {
    attachOnlyRef.current = attachOnlyOnActivate
  }, [attachOnlyOnActivate])
  const loadErrorRef = useRef(conn.loadError)
  useEffect(() => {
    loadErrorRef.current = conn.loadError
  }, [conn.loadError])
  const isViewerRef = useRef(conn.isViewer)
  useEffect(() => {
    isViewerRef.current = conn.isViewer
  }, [conn.isViewer])
  const backgroundOutstandingRef = useRef(conn.backgroundOutstanding)
  useEffect(() => {
    backgroundOutstandingRef.current = conn.backgroundOutstanding
  }, [conn.backgroundOutstanding])
  const backgroundUncertainRef = useRef(conn.backgroundUncertain)
  useEffect(() => {
    backgroundUncertainRef.current = conn.backgroundUncertain
  }, [conn.backgroundUncertain])
  const contextKeyRef = useRef(contextKey)
  useEffect(() => {
    contextKeyRef.current = contextKey
  }, [contextKey])
  const connConnectRef = useRef(connConnect)
  const preferredConfigValuesRef = useRef(preferredConfigValues)
  useEffect(() => {
    preferredConfigValuesRef.current = preferredConfigValues
  }, [preferredConfigValues])
  useEffect(() => {
    connConnectRef.current = connConnect
  }, [connConnect])
  const sessionIdRef = useRef(sessionId)
  useEffect(() => {
    sessionIdRef.current = sessionId
  }, [sessionId])
  const conversationIdRef = useRef(conversationId)
  useEffect(() => {
    conversationIdRef.current = conversationId
  }, [conversationId])
  const hadConnectionRef = useRef(false)
  const reconnectAttemptRef = useRef(0)
  const writerRetryRef = useRef(0)
  const reconnectTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const reconnectGenerationRef = useRef(0)
  useEffect(() => {
    if (conn.connectionId) hadConnectionRef.current = true
  }, [conn.connectionId])
  const modeIdRef = useRef<string | null>(modes?.current_mode_id ?? null)
  useEffect(() => {
    modeIdRef.current = modes?.current_mode_id ?? null
  }, [modes?.current_mode_id])
  // Sync activeKey when this view is the active tab
  useEffect(() => {
    if (isActive && contextKey) {
      setActiveKey(contextKey)
      touchActivity(contextKey)
    }
  }, [isActive, contextKey, setActiveKey, touchActivity])

  const clearReconnectTimer = useCallback(() => {
    if (reconnectTimerRef.current !== null) {
      clearTimeout(reconnectTimerRef.current)
      reconnectTimerRef.current = null
    }
    reconnectGenerationRef.current += 1
  }, [])
  const scheduleReconnectRef = useRef<(cause?: unknown) => void>(() => {})

  const canRetryConnection = useCallback(() => {
    const current = connectionStore.getConnection(contextKeyRef.current)
    return (
      isActiveRef.current &&
      !!workingDirRef.current?.trim() &&
      !loadErrorRef.current &&
      !current?.loadError &&
      current?.status !== "connecting" &&
      current?.status !== "connected" &&
      current?.status !== "prompting" &&
      !(
        agentTypeRef.current === "codex" &&
        connectionStore.isReplacing(contextKeyRef.current)
      )
    )
  }, [connectionStore])

  const runReconnect = useCallback(
    async (generation: number) => {
      if (generation !== reconnectGenerationRef.current) return
      reconnectTimerRef.current = null
      if (!canRetryConnection()) return
      try {
        await connConnectRef.current(
          agentTypeRef.current,
          workingDirRef.current,
          sessionIdRef.current,
          conversationIdRef.current,
          {
            attachOnly: attachOnlyRef.current,
            silent: true,
            preferredConfigValues: preferredConfigValuesRef.current,
          }
        )
      } catch (error) {
        if (generation !== reconnectGenerationRef.current) return
        if (!isExpectedConnectError(error)) scheduleReconnectRef.current(error)
        return
      }
      if (generation !== reconnectGenerationRef.current) return
      if (canRetryConnection()) {
        scheduleReconnectRef.current()
      } else {
        reconnectAttemptRef.current = 0
        clearReconnectTimer()
      }
    },
    [canRetryConnection, clearReconnectTimer]
  )

  const scheduleReconnect = useCallback(
    (cause?: unknown) => {
      if (!canRetryConnection()) return
      const writerBusy = cause instanceof SessionWriterBusyError
      if (reconnectTimerRef.current !== null) {
        if (!writerBusy) return
        clearReconnectTimer()
      }
      if (
        writerBusy &&
        writerRetryRef.current >= WRITER_RETRY_DELAYS_MS.length
      ) {
        return
      }
      const delay = writerBusy
        ? WRITER_RETRY_DELAYS_MS[writerRetryRef.current++]
        : autoReconnectDelay(++reconnectAttemptRef.current)
      const generation = ++reconnectGenerationRef.current
      reconnectTimerRef.current = setTimeout(
        () => void runReconnect(generation),
        delay
      )
    },
    [canRetryConnection, clearReconnectTimer, runReconnect]
  )

  useEffect(() => {
    scheduleReconnectRef.current = scheduleReconnect
  }, [scheduleReconnect])

  useEffect(() => {
    if (
      !isActive ||
      !workingDir?.trim() ||
      conn.loadError ||
      (agentType === "codex" && conn.replacementPending)
    ) {
      clearReconnectTimer()
      return
    }
    if (status === "connected" || status === "prompting") {
      reconnectAttemptRef.current = 0
      writerRetryRef.current = 0
      clearReconnectTimer()
      return
    }
    if (!hadConnectionRef.current) return
    if (status === "connecting") return
    scheduleReconnect()
  }, [
    agentType,
    clearReconnectTimer,
    conn.connectionId,
    conn.loadError,
    conn.replacementPending,
    isActive,
    scheduleReconnect,
    status,
    workingDir,
  ])

  useEffect(() => clearReconnectTimer, [clearReconnectTimer])

  // Auto-connect when tab becomes active and workingDir is available.
  // Depends on isActive + workingDir + agentType so that connections wait
  // for folder info to load (workingDir transitions from undefined →
  // folder.path), and so that changing folders or agents on an already-
  // connected tab triggers a reconnect. The context's connect() dedups
  // same-param calls and disconnects+reconnects when workingDir or
  // agentType differs. Status changes must NOT re-trigger this to avoid
  // infinite reconnect loops on transient errors.
  useEffect(() => {
    if (!isActive) return
    if (!workingDir?.trim()) return
    writerRetryRef.current = 0
    let cancelled = false
    connConnectRef
      .current(
        agentType,
        workingDir,
        sessionIdRef.current,
        conversationIdRef.current,
        {
          attachOnly: attachOnlyOnActivate,
          preferredConfigValues: preferredConfigValuesRef.current,
        }
      )
      .then(() => {
        if (!cancelled) {
          setLastAutoConnectError(null)
          reconnectAttemptRef.current = 0
          clearReconnectTimer()
        }
      })
      .catch((e: unknown) => {
        if (e instanceof SessionWriterBusyError) {
          if (!cancelled) scheduleReconnect(e)
          return
        }
        if (!cancelled) {
          setLastAutoConnectError({
            contextKey: contextKeyRef.current,
            agentType,
            message: normalizeErrorMessage(e),
          })
          if (!isExpectedConnectError(e)) scheduleReconnect()
        }
        if (!isExpectedConnectError(e)) {
          console.error("[ConnLifecycle] auto-connect:", e)
        }
      })
    return () => {
      cancelled = true
    }
  }, [
    agentType,
    attachOnlyOnActivate,
    clearReconnectTimer,
    isActive,
    scheduleReconnect,
    workingDir,
  ])

  // Manage task status for connection progress
  const taskIdRef = useRef<string | null>(null)
  useEffect(() => {
    if (silentReconnect) {
      if (taskIdRef.current) {
        removeTask(taskIdRef.current)
        taskIdRef.current = null
      }
      return
    }
    if (status === "connecting") {
      if (!taskIdRef.current) {
        const id = `acp-connect-${Date.now()}`
        taskIdRef.current = id
        const agent = getAgentDisplayName(agentType)
        addTask(
          id,
          t("tasks.connectingTitle", { agent }),
          t("tasks.connectingDescription")
        )
      }
      updateTask(taskIdRef.current, { status: "running" })
    } else if (status === "connected" || status === "prompting") {
      if (taskIdRef.current) {
        updateTask(taskIdRef.current, { status: "completed" })
        taskIdRef.current = null
      }
    } else if (status === "error") {
      if (taskIdRef.current) {
        updateTask(taskIdRef.current, {
          status: "failed",
          error: t("errors.connectionFailed"),
        })
        taskIdRef.current = null
      }
    } else if (status === "disconnected" || status === null) {
      if (taskIdRef.current) {
        removeTask(taskIdRef.current)
        taskIdRef.current = null
      }
    }
  }, [status, silentReconnect, addTask, updateTask, removeTask, agentType, t])

  const clearSelectorTask = useCallback(() => {
    if (selectorTaskIdRef.current) {
      removeTask(selectorTaskIdRef.current)
      selectorTaskIdRef.current = null
    }
  }, [removeTask])

  useEffect(() => {
    if (silentReconnect) {
      clearSelectorTask()
      return
    }
    const isInteractive = status === "connected" || status === "prompting"
    if (!isInteractive) {
      clearSelectorTask()
      return
    }

    if (selectorsReady) {
      clearSelectorTask()
      return
    }

    if (!selectorTaskIdRef.current) {
      const id = `acp-session-init-${Date.now()}`
      selectorTaskIdRef.current = id
      const agent = getAgentDisplayName(agentType)
      addTask(
        id,
        t("tasks.initSessionTitle", { agent }),
        t("tasks.initSessionDescription")
      )
      updateTask(id, { status: "running" })
    }
  }, [
    status,
    silentReconnect,
    selectorsReady,
    agentType,
    addTask,
    updateTask,
    clearSelectorTask,
    t,
  ])

  // Keep a ref to disconnect so the unmount cleanup always calls the
  // latest version without adding it as a dependency.
  const connDisconnectRef = useRef(connDisconnect)
  useEffect(() => {
    connDisconnectRef.current = connDisconnect
  }, [connDisconnect])
  const isTransientUnmountRef = useRef(isTransientUnmount)
  useEffect(() => {
    isTransientUnmountRef.current = isTransientUnmount
  }, [isTransientUnmount])

  // Clean up on unmount (e.g. tab closed): disconnect the ACP connection
  // so it doesn't leak, and remove lingering tasks.
  // However, if the agent is actively prompting (generating a response),
  // keep it alive so it can finish in the background — the idle sweep
  // will clean it up once it transitions back to "connected".
  useEffect(() => {
    return () => {
      // Owners keep a prompting agent alive in the background to finish the
      // turn (the idle sweep reclaims it once it returns to "connected").
      // Viewers are different: disconnect() only DETACHES them (it never
      // acpDisconnects — that belongs to the owner), so tearing a viewer down
      // mid-turn is safe and leaves the owner's agent untouched. And it's
      // necessary: the idle sweep skips viewers, so a viewer left attached
      // here would leak its WS subscription until the whole provider unmounts.
      if (
        shouldDisconnectOnUnmount({
          status: statusRef.current,
          isViewer: isViewerRef.current,
          backgroundOutstanding: backgroundOutstandingRef.current,
          backgroundUncertain: backgroundUncertainRef.current,
          transientUnmount: isTransientUnmountRef.current?.() === true,
        })
      ) {
        connDisconnectRef.current("view_unmount").catch(() => {})
      }
      if (taskIdRef.current) {
        removeTask(taskIdRef.current)
      }
      clearSelectorTask()
    }
  }, [removeTask, clearSelectorTask])

  const connectForInput = useCallback(
    async (attachOnly: boolean) => {
      // 新连接已登记但就绪事件未到达时，允许查询快照。旧连接退出时不抢跑。
      if (
        agentType === "codex" &&
        connectionStore.isReplacing(contextKey) &&
        connectionStore.getConnection(contextKey)?.status !== "connecting"
      )
        return
      const generation = reconnectGenerationRef.current
      try {
        await connConnect(agentType, workingDir, sessionId, conversationId, {
          attachOnly,
          preferredConfigValues: preferredConfigValuesRef.current,
        })
      } catch (error) {
        if (
          error instanceof SessionWriterBusyError &&
          generation === reconnectGenerationRef.current
        ) {
          scheduleReconnect(error)
        }
        throw error
      }
      // 同一请求可能已合并到尚未返回的后台连接。手动重连清除了旧计时器，
      // 若还没有可用连接，继续由现有生命周期负责重试。
      if (
        agentType === "codex" &&
        sessionId &&
        generation === reconnectGenerationRef.current &&
        !connectionStore.getConnection(contextKey)
      ) {
        scheduleReconnect()
      }
    },
    [
      agentType,
      connConnect,
      connectionStore,
      contextKey,
      conversationId,
      scheduleReconnect,
      sessionId,
      workingDir,
    ]
  )

  const ensureConnected = useCallback(async () => {
    // Respect the caller's readiness gate — e.g. historical conversations
    // set isActive=false until the session's external_id resolves, to
    // avoid connecting with sessionId=undefined and orphaning context.
    if (!isActive) return
    // 聊天目录异步创建；焦点和发送入口也等待目录就绪后的自动连接。
    if (!workingDir?.trim()) return
    touchActivity(contextKey)
    const matchesTarget =
      conn.connectionId != null &&
      conn.agentType === agentType &&
      (conn.connectedWorkingDir ?? null) === (workingDir ?? null)
    if (
      !matchesTarget ||
      !status ||
      status === "disconnected" ||
      status === "error"
    ) {
      setLastAutoConnectError(null)
      await connectForInput(attachOnlyOnActivate)
    }
  }, [
    isActive,
    agentType,
    workingDir,
    status,
    conn.connectionId,
    conn.agentType,
    conn.connectedWorkingDir,
    connectForInput,
    contextKey,
    attachOnlyOnActivate,
    touchActivity,
  ])

  const reconnect = useCallback(async () => {
    if (!canConnect || !workingDir?.trim()) {
      throw new Error(
        conn.loadError ?? conn.error ?? t("errors.connectionFailed")
      )
    }
    clearReconnectTimer()
    reconnectAttemptRef.current = 0
    writerRetryRef.current = 0
    setLastAutoConnectError(null)
    touchActivity(contextKey)
    // 显式重连仍先发现并复用存活连接；已失效时恢复原会话。
    // 旧的 viewer 身份和激活时的 attach-only 策略不能阻止恢复。
    console.info("[ConnLifecycle] manual reconnect", { contextKey, agentType })
    try {
      await connectForInput(false)
    } catch (error) {
      if (!(error instanceof SessionWriterBusyError)) throw error
    }
  }, [
    canConnect,
    workingDir,
    conn.loadError,
    conn.error,
    t,
    clearReconnectTimer,
    touchActivity,
    contextKey,
    connectForInput,
    agentType,
  ])

  const handleFocus = useCallback(() => {
    ensureConnected().catch((e: unknown) => {
      if (
        !isExpectedConnectError(e) &&
        !(e instanceof SessionWriterBusyError)
      ) {
        console.error("[ConnLifecycle] connect:", e)
      }
    })
  }, [ensureConnected])

  const autoConnectError =
    status === "connected" || status === "prompting"
      ? null
      : lastAutoConnectError?.contextKey === contextKey &&
          lastAutoConnectError.agentType === agentType
        ? lastAutoConnectError.message
        : null

  // sendPrompt, connCancel, connRespondPermission are stable (depend
  // only on actions + contextKey), so these callbacks are effectively stable.
  const handleSend = useCallback(
    (
      draft: PromptDraft,
      modeId?: string | null,
      opts?: {
        folderId?: number | null
        conversationId?: number | null
        clientMessageId?: string | null
        onTurnInProgress?: () => void
        onModeError?: (error: unknown, previousModeId: string | null) => void
        onError?: (error: unknown) => void
      }
    ): Promise<boolean> => {
      touchActivity(contextKey)
      const onTurnInProgress = opts?.onTurnInProgress
      return (async () => {
        await waitForSendPreflight(ensureConnected(), "connect_timeout")
        const currentModeId = modeIdRef.current
        if (modeId && modeId !== currentModeId) {
          try {
            await waitForSendPreflight(connSetMode(modeId), "mode_timeout")
          } catch (error) {
            if (error instanceof SendPreflightTimeout) throw error
            opts?.onModeError?.(error, currentModeId)
            throw error
          }
          // Optimistically track selected mode to avoid duplicate set_mode
          // calls before CurrentModeUpdate arrives from the agent.
          modeIdRef.current = modeId
        }
        await sendPrompt(draft.blocks, opts)
        return true
      })().catch((e: unknown) => {
        if (e instanceof TurnBusyError) {
          // A turn was already in flight on the connection (another
          // co-controlling client, or a "prompting" status this client hadn't
          // observed yet). Not an error — the draft is re-queued by the caller
          // so it auto-sends when the current turn finishes.
          onTurnInProgress?.()
          return false
        }
        opts?.onError?.(e)
        console.error("[ConnLifecycle] sendPrompt:", e)
        return false
      })
    },
    [connSetMode, ensureConnected, sendPrompt, contextKey, touchActivity]
  )

  const handleCancel = useCallback(() => {
    connCancel().catch((e: unknown) =>
      console.error("[ConnLifecycle] cancel:", e)
    )
  }, [connCancel])

  const handleSetConfigOption = useCallback(
    (configId: string, valueId: string): Promise<void> => {
      touchActivity(contextKey)
      return waitForSendPreflight(ensureConnected(), "connect_timeout").then(
        () => connSetConfigOption(configId, valueId)
      )
    },
    [connSetConfigOption, contextKey, ensureConnected, touchActivity]
  )

  const handleRespondPermission = useCallback(
    (requestId: string, optionId: string) => {
      touchActivity(contextKey)
      return connRespondPermission(requestId, optionId)
    },
    [connRespondPermission, contextKey, touchActivity]
  )

  return {
    conn,
    modeLoading,
    configOptionsLoading,
    selectorsLoading,
    autoConnectError,
    ensureConnected,
    reconnect,
    handleFocus,
    handleSend,
    handleSetConfigOption,
    handleCancel,
    handleRespondPermission,
  }
}
