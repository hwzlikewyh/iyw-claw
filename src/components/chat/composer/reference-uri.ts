import { ALL_AGENT_TYPES, isAgentType } from "@/lib/types"
import { randomUUID } from "@/lib/utils"
import { fusionFileId } from "@/lib/fusion-file-reference"

import type { ReferenceAttrs } from "./types"
import { parseElementReferenceUri } from "./element-reference"

// The reference uri grammar, shared by two consumers: editor draft restore
// (from-prompt-blocks.ts) and transcript badge rendering
// (ai-elements/markdown-link.tsx). Mirrors the schemes the adapters emit
// (suggestion/adapters.ts) and the node's allow-list (nodes/reference-node.ts).
const AGENT_URI = /^iyw-claw:\/\/agent\/(.+)$/i
const SESSION_URI = /^iyw-claw:\/\/session\/(.+)$/i
const COMMIT_URI = /^iyw-claw:\/\/commit\/.*@(.+)$/i
// command / skill / expert tokens, surfaced as badges in transcript user messages
// (rehype-command-badges.ts). The label carries the literal `/`·`$` prefix.
const SKILL_URI = /^iyw-claw:\/\/skill\/(.+)$/i

// A path-less attached file (local-desktop paste/drop of inline bytes — an
// embedded `resource` or a `data:` link) can't live in the doc by its real uri,
// so its inline badge carries this synthetic display uri while the real
// bytes-bearing block is held in a send-time map keyed by it (see
// message-input's `embeddedPayloadsRef`). `iyw-claw://` (not `file://`) is used on
// purpose: it is never a real filesystem path (so it can't collide with a
// genuine attachment) and it survives Streamdown's sanitize/harden pipeline, so
// the transcript renders it as an inert file badge rather than a blocked link.
const EMBEDDED_URI_PREFIX = "iyw-claw://embedded/"

/** Mint a fresh inert display uri for a path-less embedded attachment badge. */
export function buildEmbeddedReferenceUri(): string {
  return `${EMBEDDED_URI_PREFIX}${randomUUID()}`
}

/** Whether `uri` is an embedded-attachment display uri (see {@link buildEmbeddedReferenceUri}). */
export function isEmbeddedReferenceUri(uri: string): boolean {
  return uri.toLowerCase().startsWith(EMBEDDED_URI_PREFIX)
}

export function parseFusionFileReference(
  uri: string,
  label?: string
): ReferenceAttrs | null {
  const fileId = fusionFileId(uri)
  if (!fileId) return null
  const name = label?.trim()
  return {
    refType: "file",
    id: fileId,
    label:
      name && name !== uri && name !== fileId
        ? name
        : `attachment.${fileId.split(".").pop()}`,
    uri,
    meta: { fileKind: "file" },
  }
}

/**
 * Parse a composer reference uri (`file://` / `iyw-claw://…`) back into
 * {@link ReferenceAttrs}, or null when it isn't a recognized reference scheme
 * (in which case the caller treats it as a plain link / attachment).
 *
 * `label` is the human-readable text (a sent resource's name, or a markdown
 * link's text); it falls back to the uri basename or `#id` when empty.
 */
export function parseIywClawReferenceUri(
  uri: string,
  label: string
): ReferenceAttrs | null {
  const file = parseFusionFileReference(uri, label)
  if (file) return file
  const lower = uri.toLowerCase()
  if (lower.startsWith("iyw-claw://element/")) {
    return parseElementReferenceUri(uri, label)
  }

  if (lower.startsWith("file:")) {
    const base = fileBaseName(uri)
    let fileKind: "file" | "dir" = "file"
    try {
      fileKind = new URL(uri).pathname.endsWith("/") ? "dir" : "file"
    } catch {
      // Keep the conservative file fallback for malformed historical URIs.
    }
    return {
      refType: "file",
      id: base || uri,
      label: label || base || uri,
      uri,
      meta: { fileKind },
    }
  }

  const agent = uri.match(AGENT_URI)
  if (agent) {
    const type = agent[1]
    if (!isAgentType(type)) return null
    return {
      refType: "agent",
      // The transcript link text is `@name`; strip a single leading `@` so the
      // restored badge reads `name`, matching a live-inserted agent badge.
      id: type,
      label: (label || type).replace(/^@/, "") || type,
      uri,
      meta: { agentType: type },
    }
  }

  const session = uri.match(SESSION_URI)
  if (session) {
    const id = session[1]
    // Current format is `iyw-claw://session/<conversation_id>` (a bare numeric id),
    // which matches no agent-type prefix and so degrades to a session badge
    // without an agent icon — fine, since the live-inserted badge carries the
    // agent via `meta` and get_session_info resolves the agent server-side.
    // LEGACY links `iyw-claw://session/<agent_type>_<external_id>` (still present in
    // historical transcripts) keep their agent icon: the type is recovered by
    // prefix match against the known set — never by splitting on the first `_`,
    // since agent types themselves contain underscores (claude_code, open_code,
    // open_claw).
    const agentType = ALL_AGENT_TYPES.find((type) => id.startsWith(`${type}_`))
    return {
      refType: "session",
      id,
      label: label || `#${id}`,
      uri,
      meta: agentType ? { agentType } : null,
    }
  }

  const commit = uri.match(COMMIT_URI)
  if (commit) {
    const hash = commit[1]
    const shortHash = hash.slice(0, 7)
    return {
      refType: "commit",
      id: hash,
      label: label || shortHash,
      uri,
      meta: { shortHash },
    }
  }

  const skill = uri.match(SKILL_URI)
  if (skill) {
    let id = skill[1]
    try {
      id = decodeURIComponent(id)
    } catch {
      // keep the raw segment if it isn't valid percent-encoding
    }
    return {
      refType: "skill",
      id,
      label: (label || id).replace(/^[/$]/, "") || id,
      uri,
      meta: null,
    }
  }

  // A path-less embedded attachment: render as an inert file badge (the bytes
  // live out of band, so there is nothing to open — the badge name comes from
  // the link text the composer serialized).
  if (isEmbeddedReferenceUri(uri)) {
    return {
      refType: "file",
      id: label || "resource",
      label: label || "resource",
      uri,
      meta: { fileKind: "file" },
    }
  }

  return null
}

/** Best-effort basename of a `file://` (or any path-shaped) uri. */
function fileBaseName(uri: string): string {
  const path = uri.replace(/^[a-z]+:\/+/i, "")
  const last = path.split("/").filter(Boolean).pop() ?? ""
  try {
    return decodeURIComponent(last)
  } catch {
    return last
  }
}
