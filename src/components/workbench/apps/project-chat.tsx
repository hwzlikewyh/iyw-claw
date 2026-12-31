"use client"

import {
  createContext,
  useContext,
  useLayoutEffect,
  useSyncExternalStore,
} from "react"

export type PendingInput = { queued: boolean; ephemeral: boolean }
export function projectInputs() {
  const values = new Map<string, PendingInput>()
  const observers = new Set<() => void>()
  return {
    get: (tab: string) => values.get(tab),
    update(tab: string, input?: PendingInput) {
      const previous = values.get(tab)
      if (input) values.set(tab, input)
      else values.delete(tab)
      if (!!input?.queued !== !!previous?.queued)
        observers.forEach((notify) => notify())
    },
    subscribe(notify: () => void) {
      observers.add(notify)
      return () => {
        observers.delete(notify)
      }
    },
  }
}
export const ProjectInputs = createContext<ReturnType<
  typeof projectInputs
> | null>(null)

const skip = () => () => {}
export function useProjectQueue(tabId: string) {
  const inputs = useContext(ProjectInputs)
  return useSyncExternalStore(
    inputs?.subscribe ?? skip,
    () => !!inputs?.get(tabId)?.queued,
    () => false
  )
}

export function useProjectInput(
  tabId: string,
  { queued, ephemeral }: PendingInput
) {
  const inputs = useContext(ProjectInputs)
  useLayoutEffect(() => {
    if (!inputs) return
    inputs.update(tabId, { queued, ephemeral })
    return () => inputs.update(tabId)
  }, [inputs, tabId, queued, ephemeral])
}

export const ProjectChat = createContext<{
  tabId: string
  quick: boolean
  visible: boolean
  assistantTools: HTMLDivElement | null
  sent: () => void
  expand: () => void
} | null>(null)

export function afterAccepted(
  result: boolean | void | Promise<boolean>,
  sent: () => void
) {
  if (result instanceof Promise)
    return result.then((ok) => {
      if (ok) sent()
      return ok
    })
  if (result !== false) sent()
  return result
}

export function useProjectChat() {
  return useContext(ProjectChat)
}
