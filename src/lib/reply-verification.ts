import type { ReplyAnchor, SideQuestionEntry } from "./side-question"

const sources = new WeakMap<Element, ReplyAnchor>()

export function bindReplySource(element: Element, anchor: ReplyAnchor) {
  sources.set(element, anchor)
  return () => {
    sources.delete(element)
  }
}

export function selectedReplySource(node: Node, container: Element) {
  let element = node instanceof Element ? node : node.parentElement
  while (element && element !== container) {
    const source = sources.get(element)
    if (source) return source
    element = element.parentElement
  }
}

// FNV-1a 64，两段 32 位运算也适用于非安全上下文的浏览器。
export function replyFingerprint(text: string) {
  let hi = 0xcbf29ce4,
    lo = 0x84222325
  for (const byte of new TextEncoder().encode(
    text.replace(/\s+/g, " ").trim()
  )) {
    lo = (lo ^ byte) >>> 0
    const low = lo * 0x1b3
    hi = (hi * 0x1b3 + Math.floor(low / 0x100000000) + ((lo << 8) >>> 0)) >>> 0
    lo = low >>> 0
  }
  return hi.toString(16).padStart(8, "0") + lo.toString(16).padStart(8, "0")
}

function match(source: ReplyAnchor, reply: ReplyAnchor) {
  if (source.nativeId && reply.nativeId)
    return source.nativeId === reply.nativeId ? 3 : 0
  if (
    source.messageId === reply.messageId &&
    source.start === reply.start &&
    source.fingerprint === reply.fingerprint
  )
    return 2
  // 实时消息转为落盘 ID 时，以同一轮的时间区间和完整回复共同定位。
  if (source.fingerprint !== reply.fingerprint) return 0
  if (
    source.promptId &&
    source.promptId === reply.promptId &&
    !/^turn-\d+$/.test(source.promptId)
  )
    return 2
  return (source.start === reply.start && source.end === reply.end) ||
    (source.start < reply.end && reply.start < source.end)
    ? 1
    : 0
}

export function placeVerifications(
  anchors: (ReplyAnchor | undefined)[],
  entries: SideQuestionEntry[]
) {
  const placed = new Map<number, SideQuestionEntry[]>()
  for (const entry of entries) {
    if (entry.purpose !== "verification" || !entry.source) continue
    let best = 0
    let index = -1
    for (const [i, reply] of anchors.entries()) {
      if (!reply) continue
      const score = match(entry.source, reply)
      if (score > best) {
        best = score
        index = i
      } else if (score && score === best) {
        index = -1
      }
    }
    if (index !== -1) placed.set(index, [...(placed.get(index) ?? []), entry])
  }
  return placed
}
