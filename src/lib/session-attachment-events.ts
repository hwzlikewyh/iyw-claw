import type { ReferenceAttrs } from "@/components/chat/composer/types"
import type { ComposerPluginChoice } from "@/lib/composer-plugins"

const readyDrafts = new Set<string>()
const draftReadyEvents = new EventTarget()
const DRAFT_READY_TIMEOUT_MS = 5_000

export function registerReadySessionDraft(tabId: string) {
  readyDrafts.add(tabId)
  draftReadyEvents.dispatchEvent(new Event(tabId))
  return () => {
    readyDrafts.delete(tabId)
  }
}

export function waitForSessionDraft(tabId: string): Promise<boolean> {
  if (readyDrafts.has(tabId)) return Promise.resolve(true)
  return new Promise((resolve) => {
    const onReady = () => {
      clearTimeout(timer)
      resolve(true)
    }
    const timer = setTimeout(() => {
      draftReadyEvents.removeEventListener(tabId, onReady)
      resolve(false)
    }, DRAFT_READY_TIMEOUT_MS)
    draftReadyEvents.addEventListener(tabId, onReady, { once: true })
  })
}

export const ATTACH_FILE_TO_SESSION_EVENT = "iyw-claw:attach-file-to-session"

export interface AttachFileToSessionDetail {
  tabId: string
  path: string
  /**
   * Optional 1-based, inclusive line span to attach as a ranged file badge
   * (`foo.ts:10-25`). Omitted by whole-file callers (file tree, git changes);
   * supplied by the editor's "add selection to chat". When present the consumer
   * encodes it into the badge uri (`file://…#L10-25`) and label.
   */
  range?: { start: number; end: number }
}

export function emitAttachFileToSession(
  detail: AttachFileToSessionDetail
): void {
  if (typeof window === "undefined") return
  window.dispatchEvent(
    new CustomEvent<AttachFileToSessionDetail>(ATTACH_FILE_TO_SESSION_EVENT, {
      detail,
    })
  )
}

export const APPEND_TEXT_TO_SESSION_EVENT = "iyw-claw:append-text-to-session"

export interface AppendTextToSessionDetail {
  tabId: string
  text: string
}

export function emitAppendTextToSession(
  detail: AppendTextToSessionDetail
): boolean {
  if (typeof window === "undefined") return false
  return !window.dispatchEvent(
    new CustomEvent<AppendTextToSessionDetail>(APPEND_TEXT_TO_SESSION_EVENT, {
      detail,
      cancelable: true,
    })
  )
}

export const INSERT_REFERENCE_TO_SESSION_EVENT =
  "iyw-claw:insert-reference-to-session"

export interface InsertReferenceToSessionDetail {
  tabId: string
  reference: ReferenceAttrs
}

export function emitInsertReferenceToSession(
  detail: InsertReferenceToSessionDetail
): boolean {
  if (typeof window === "undefined") return false
  return !window.dispatchEvent(
    new CustomEvent<InsertReferenceToSessionDetail>(
      INSERT_REFERENCE_TO_SESSION_EVENT,
      { detail, cancelable: true }
    )
  )
}

export const INSERT_PLUGIN_REFERENCE_TO_SESSION_EVENT =
  "iyw-claw:insert-plugin-reference-to-session"

export interface InsertPluginReferenceToSessionDetail {
  tabId: string
  plugin: ComposerPluginChoice
  instruction: string
}

export function emitInsertPluginReferenceToSession(
  detail: InsertPluginReferenceToSessionDetail
): boolean {
  if (typeof window === "undefined") return false
  return !window.dispatchEvent(
    new CustomEvent<InsertPluginReferenceToSessionDetail>(
      INSERT_PLUGIN_REFERENCE_TO_SESSION_EVENT,
      { detail, cancelable: true }
    )
  )
}

export const ATTACH_IMAGE_TO_SESSION_EVENT = "iyw-claw:attach-image-to-session"

export interface AttachImageToSessionDetail {
  tabId: string
  data: string
  mimeType: string
  name: string
}

export function emitAttachImageToSession(
  detail: AttachImageToSessionDetail
): boolean {
  if (typeof window === "undefined") return false
  return !window.dispatchEvent(
    new CustomEvent<AttachImageToSessionDetail>(ATTACH_IMAGE_TO_SESSION_EVENT, {
      detail,
      cancelable: true,
    })
  )
}
