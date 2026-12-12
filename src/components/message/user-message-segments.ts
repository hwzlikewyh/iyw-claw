import {
  parseFusionFileReference,
  parseIywClawReferenceUri,
} from "@/components/chat/composer/reference-uri"
import type { ReferenceAttrs } from "@/components/chat/composer/types"
import { findBareFusionFiles } from "@/lib/fusion-file-reference"
import { INVOCATION_TOKEN_RE } from "@/lib/invocation-token"
import { findPluginPromptInstructions } from "@/lib/plugin-prompt"
import {
  tokenizeReferenceLinks,
  unescapeReferenceLabel,
} from "@/lib/reference-link"
import {
  localFilePromptLabel,
  localFilePromptUri,
  splitLocalFilePrompts,
} from "@/lib/local-file-prompt"

export type UserMessageSegment =
  | { kind: "text"; text: string }
  | { kind: "reference"; attrs: ReferenceAttrs }

const REFERENCE_SCHEME = /^(?:file:|iyw-claw:|fusion-file:)/i

function unwrapDestination(destination: string): string {
  const trimmed = destination.trim()
  return trimmed.startsWith("<") && trimmed.endsWith(">")
    ? trimmed.slice(1, -1).trim()
    : trimmed
}

function pushProseSegments(value: string, output: UserMessageSegment[]): void {
  let cursor = 0
  for (const match of findBareFusionFiles(value)) {
    const attrs = parseFusionFileReference(match[0])
    if (!attrs) continue
    pushInvocationSegments(value.slice(cursor, match.index), output)
    output.push({ kind: "reference", attrs })
    cursor = match.index + match[0].length
  }
  pushInvocationSegments(value.slice(cursor), output)
}

function pushInvocationSegments(
  value: string,
  output: UserMessageSegment[]
): void {
  INVOCATION_TOKEN_RE.lastIndex = 0
  let lastIndex = 0
  let match: RegExpExecArray | null
  while ((match = INVOCATION_TOKEN_RE.exec(value)) !== null) {
    const token = match[2]
    const tokenStart = match.index + match[1].length
    if (tokenStart > lastIndex) {
      output.push({ kind: "text", text: value.slice(lastIndex, tokenStart) })
    }
    const slug = token.slice(1)
    const attrs = parseIywClawReferenceUri(
      `iyw-claw://skill/${encodeURIComponent(slug)}`,
      token
    )
    if (attrs)
      attrs.meta = {
        ...attrs.meta,
        invocationPrefix: token.startsWith("$") ? "$" : "/",
      }
    output.push(
      attrs ? { kind: "reference", attrs } : { kind: "text", text: token }
    )
    lastIndex = INVOCATION_TOKEN_RE.lastIndex
  }
  if (lastIndex < value.length) {
    output.push({ kind: "text", text: value.slice(lastIndex) })
  }
}

export function parseUserMessageSegments(text: string): UserMessageSegment[] {
  const output: UserMessageSegment[] = []
  for (const segment of splitLocalFilePrompts(text)) {
    if (segment.type === "file") {
      const label = localFilePromptLabel(segment.path)
      output.push({
        kind: "reference",
        attrs: {
          refType: "file",
          id: segment.path,
          label,
          uri: localFilePromptUri(segment.path, segment.fileKind),
          meta: { fileKind: segment.fileKind },
        },
      })
      continue
    }
    pushReferenceSegments(segment.value, output)
  }
  return output
}

function pushReferenceSegments(
  text: string,
  output: UserMessageSegment[]
): void {
  for (const token of tokenizeReferenceLinks(text)) {
    if (token.type === "link") {
      const destination = unwrapDestination(token.destination)
      if (REFERENCE_SCHEME.test(destination)) {
        const attrs = parseIywClawReferenceUri(
          destination,
          unescapeReferenceLabel(token.label)
        )
        if (attrs) {
          output.push({ kind: "reference", attrs })
          continue
        }
      }
      output.push({ kind: "text", text: token.raw })
      continue
    }
    pushPluginSegments(token.value, output)
  }
}

function pushPluginSegments(text: string, output: UserMessageSegment[]): void {
  let cursor = 0
  for (const plugin of findPluginPromptInstructions(text)) {
    pushProseSegments(text.slice(cursor, plugin.start), output)
    output.push({
      kind: "reference",
      attrs: {
        refType: "skill",
        id: plugin.pluginSlug,
        label: plugin.label,
        uri: null,
        meta: { composerSource: { kind: "plugin", slug: plugin.pluginSlug } },
      },
    })
    cursor = plugin.end
  }
  pushProseSegments(text.slice(cursor), output)
}
