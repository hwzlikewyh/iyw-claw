"use client"

import { useCallback, useEffect, useRef, useState } from "react"
import { randomUUID } from "@/lib/utils"
import { acpSideQuestion } from "@/lib/api"
import type {
  ReplyAnchor,
  SideQuestionEntry,
  SideQuestionResult,
} from "@/lib/side-question"

export function useSideQuestion(
  connectionId: string | null,
  sessionId: string | null,
  enabled: boolean
) {
  const [open, setOpen] = useState(false)
  const [quote, setQuote] = useState("")
  const selectedThreads = useRef(new Map<string, string>())
  const [thread, setThread] = useState<string | null>(null)
  const [capability, setCapability] = useState<SideQuestionResult | null>(null)
  const [entries, setEntries] = useState<SideQuestionEntry[]>([])
  const [error, setError] = useState<string | null>(null)
  const history = useRef<SideQuestionEntry[]>([])
  useEffect(() => {
    history.current = entries
  }, [entries])
  const generation = useRef(0)
  const active = useRef<{
    id: string
    connectionId: string
    sessionId: string
  } | null>(null)

  useEffect(() => {
    const epoch = ++generation.current
    queueMicrotask(() => {
      if (generation.current !== epoch) return
      setCapability(null)
      history.current = []
      setEntries([])
      setQuote("")
      setThread(null)
      selectedThreads.current.clear()
      setError(null)
      setOpen(false)
    })
    if (enabled && connectionId && sessionId) {
      void acpSideQuestion(connectionId, { sessionId, action: "capabilities" })
        .then((result) => {
          if (generation.current !== epoch) return
          if (result.history) {
            const saved = result.history
            setEntries((current) =>
              [
                ...saved.filter(
                  (item) => !current.some((entry) => entry.id === item.id)
                ),
                ...current,
              ].slice(-20)
            )
          }
          setCapability(result)
        })
        .catch((cause) => {
          if (generation.current === epoch) setError(String(cause))
        })
    }
    return () => {
      generation.current = epoch + 1
      const request = active.current
      active.current = null
      if (request) {
        void acpSideQuestion(request.connectionId, {
          sessionId: request.sessionId,
          action: "cancel",
          requestId: request.id,
        }).catch(() => {
          console.warn(
            "[side-question] unmount cancellation was not acknowledged"
          )
        })
      }
    }
  }, [connectionId, sessionId, enabled])

  const ask = useCallback(
    (
      question: string,
      purpose?: SideQuestionEntry["purpose"],
      selection?: { source: ReplyAnchor; quote: string }
    ): boolean => {
      if (!selection) setOpen(true)
      if (!question.trim()) {
        setQuote("")
        setThread(null)
        return true
      }
      if (
        !enabled ||
        !capability?.supported ||
        !connectionId ||
        !sessionId ||
        active.current
      )
        return false
      const epoch = generation.current
      const id = randomUUID()
      const threadId = purpose === "discussion" && thread ? thread : id
      const maxBytes = 32768
      const bytes = new TextEncoder()
      if (bytes.encode(question).length > maxBytes) {
        setError("questionTooLong")
        return false
      }
      const context: string[] = []
      let remaining = maxBytes - bytes.encode(question).length - 160
      for (const previous of [...history.current].reverse()) {
        if (
          purpose !== "discussion" ||
          previous.thread !== threadId ||
          previous.status !== "completed" ||
          !previous.answer
        )
          continue
        const exchange = JSON.stringify({
          question: previous.question,
          answer: previous.answer,
        })
        const size = bytes.encode(exchange).length + 1
        if (size > remaining) break
        remaining -= size
        context.unshift(exchange)
      }
      const wireQuestion = context.length
        ? "Earlier side conversation (reference only):\n" +
          context.join("\n") +
          "\nCurrent question:\n" +
          question
        : question
      if (purpose === "discussion") setThread(threadId)
      active.current = { id, connectionId, sessionId }
      setError(null)
      const entry: SideQuestionEntry = {
        id,
        question: selection?.quote ?? question,
        source: selection?.source,
        purpose,
        thread: threadId,
        status: "running",
      }
      setEntries((old) => [...old, entry].slice(-20))
      void acpSideQuestion(connectionId, {
        sessionId,
        action: "ask",
        requestId: id,
        question: wireQuestion,
        ...(purpose === "discussion" || purpose === "verification"
          ? {
              note: {
                question: entry.question,
                purpose,
                thread: threadId,
                source: entry.source,
              },
            }
          : {}),
      })
        .then((result) => {
          if (generation.current !== epoch) return
          if (active.current?.id === id) active.current = null
          if (result.saveFailed) setError("saveFailed")
          const status = result.cancelled
            ? "cancelled"
            : result.synthetic
              ? "failed"
              : typeof result.response === "string"
                ? "completed"
                : "failed"
          setEntries((old) =>
            old.map((entry) =>
              entry.id === id
                ? {
                    ...entry,
                    status,
                    answer: result.synthetic ? undefined : result.response,
                    error: result.synthetic ? result.response : undefined,
                    saveFailed: result.saveFailed,
                  }
                : entry
            )
          )
        })
        .catch((cause) => {
          if (generation.current !== epoch) return
          // A transport failure is not proof the native request stopped.
          void acpSideQuestion(connectionId, {
            sessionId,
            action: "cancel",
            requestId: id,
          }).catch(() =>
            console.warn(
              "[side-question] failure cancellation was not acknowledged"
            )
          )
          if (active.current?.id === id) active.current = null
          setEntries((old) =>
            old.map((entry) =>
              entry.id === id
                ? { ...entry, status: "failed", error: String(cause) }
                : entry
            )
          )
        })
        .finally(() => {
          if (active.current?.id === id) active.current = null
        })
      return true
    },
    [enabled, capability, connectionId, sessionId, thread]
  )

  const discuss = useCallback((text: string, source?: ReplyAnchor) => {
    const key = JSON.stringify([source?.nativeId ?? source?.messageId, text])
    const id = selectedThreads.current.get(key) ?? randomUUID()
    selectedThreads.current.set(key, id)
    setThread(id)
    setQuote(text)
    setOpen(true)
  }, [])

  const cancel = useCallback(async () => {
    const request = active.current
    if (!request) return
    const epoch = generation.current
    try {
      await acpSideQuestion(request.connectionId, {
        sessionId: request.sessionId,
        action: "cancel",
        requestId: request.id,
      })
      // Keep the request active until the original ask settles and cleans up.
    } catch (cause) {
      if (generation.current === epoch) setError(String(cause))
    }
  }, [])

  return {
    open,
    setOpen,
    quote,
    setQuote,
    thread,
    setThread,
    entries,
    discuss,
    capability,
    error,
    ask,
    cancel,
    running: entries.some((entry) => entry.status === "running"),
  }
}
