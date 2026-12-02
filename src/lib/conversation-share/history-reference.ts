import {
  tokenizeReferenceLinks,
  unescapeReferenceLabel,
} from "@/lib/reference-link"

const reference =
  /^#share-(plugin|skill|expert|file|folder|agent|session|commit|element|knowledge|resource)(?:\?invoke=([^\s)]+))?$/

export function shareHistoryParts(text: string) {
  return tokenizeReferenceLinks(text).map((token) => {
    if (token.type === "text") return { text: token.value }
    const match = reference.exec(token.destination)
    if (!match) return { text: token.raw }
    const label = unescapeReferenceLabel(token.label)
    let prompt = label
    if (match[2]) {
      try {
        const invocation = decodeURIComponent(match[2])
        if (/^[/$][A-Za-z][\w-]*$/.test(invocation)) prompt = invocation
      } catch {
        /* 使用显示名称 */
      }
    }
    return { kind: match[1], text: label, prompt }
  })
}

export function shareTextForComposer(text: string) {
  return shareHistoryParts(text)
    .map((part) => part.prompt ?? part.text)
    .join("")
}
