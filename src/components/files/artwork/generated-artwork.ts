import type { AdaptedContentPart } from "@/lib/adapters/ai-elements-adapter"
import { isImageGenerationToolName } from "@/lib/image-delivery"
import { artworkFormat, type ArtworkFormat } from "@/lib/binary-preview"
import {
  parseNestedRecord,
  parseRecord,
} from "@/components/message/current-reply-artifact-result"

export type ArtworkResult =
  | {
      kind: "layers"
      urls: string[]
      names: string[]
      partial: boolean
      uncertainOrder: boolean
    }
  | { kind: ArtworkFormat; url: string; expectedFrames?: number }

type RecordValue = Record<string, unknown>
const MAX_LAYERS = 16
const MAX_LABEL = 80
const MAX_URL_LENGTH = 4096
const MAX_GROUPS = 64

export function generatedArtwork(parts: AdaptedContentPart[]) {
  const results: ArtworkResult[] = []
  const seen = new Set<string>()
  for (const output of imageOutputs(parts)) {
    if (seen.has(output)) continue
    seen.add(output)
    const root = outputRoot(output)
    if (!root) continue
    for (const run of runs(root)) {
      results.push(...parseRun(run))
      if (results.length >= MAX_GROUPS) return results.slice(0, MAX_GROUPS)
    }
  }
  return results
}

function* imageOutputs(parts: AdaptedContentPart[]): Generator<string> {
  for (const part of parts) {
    if (part.type === "goal-run" || part.type === "tool-group") {
      yield* imageOutputs(part.items)
      continue
    }
    if (part.type !== "generated-image" && part.type !== "tool-call") continue
    const name =
      part.type === "generated-image" ? part.sourceToolName : part.toolName
    const output =
      part.type === "generated-image" ? part.sourceToolOutput : part.output
    if (output && isImageGenerationToolName(String(name))) yield output
  }
}

function outputRoot(output: string) {
  const parsed = parseRecord(output)
  const result = parseNestedRecord(parsed?.result)
  for (const item of [result, parsed]) {
    const structured = parseNestedRecord(
      item?.structuredContent ?? item?.structured_content
    )
    if (structured) return structured
    if (item && (Array.isArray(item.images) || Array.isArray(item.items)))
      return item
    const nested = contentRoot(item?.content)
    if (nested) return nested
  }
  return null
}

function contentRoot(content: unknown) {
  if (!Array.isArray(content)) return null
  for (const block of content) {
    const text = parseNestedRecord(block)?.text
    const root = typeof text === "string" ? parseRecord(text) : null
    if (root && (Array.isArray(root.images) || Array.isArray(root.items)))
      return root
  }
  return null
}

function runs(root: RecordValue): RecordValue[] {
  const groups = Array.isArray(root.items) ? root.items : [root]
  return groups.flatMap((value) => {
    const group = parseNestedRecord(value)
    if (!group) return []
    const list = group.runs ?? parseNestedRecord(group.metadata)?.runs
    if (!Array.isArray(list)) return [group]
    return list
      .map(parseNestedRecord)
      .filter((r) => r !== null)
      .map((run) => ({ type: group.type, ...run }))
  })
}

function imageUrl(value: unknown) {
  const url = typeof value === "string" ? value : parseNestedRecord(value)?.url
  if (typeof url !== "string" || url.length > MAX_URL_LENGTH) return null
  try {
    const parsed = new URL(url)
    if (parsed.protocol !== "https:" || parsed.username || parsed.password)
      return null
    return url
  } catch {
    return null
  }
}

function parseRun(run: RecordValue): ArtworkResult[] {
  if (
    run.status &&
    !["succeeded", "partial", "completed"].includes(String(run.status))
  )
    return []
  const metadata = parseNestedRecord(run.metadata) ?? {}
  const images = Array.isArray(run.images) ? run.images : []
  if (isLayerResult(metadata, run))
    return parseLayerRun(images, metadata, run.status === "partial")
  return images.flatMap((image, index) => specialFile(image, metadata, index))
}

function isLayerResult(metadata: RecordValue, run: RecordValue) {
  const last = Array.isArray(metadata.attempts)
    ? parseNestedRecord(metadata.attempts[metadata.attempts.length - 1])
    : null
  const kind = last?.type ?? run.type ?? run.operation
  return (
    ["returned", "top_first", "bottom_first"].includes(
      String(metadata.layer_order)
    ) ||
    metadata.explicit_layers === true ||
    ["split-layers", "separate-layers"].includes(String(kind)) ||
    (["f_tools", "g_tools_generate_image"].includes(String(kind)) &&
      Array.isArray(metadata.output_dimensions))
  )
}

function specialFile(
  image: unknown,
  metadata: RecordValue,
  index: number
): ArtworkResult[] {
  const url = imageUrl(image)
  if (!url) return []
  const format = outputKind(metadata, url, index)
  if (!format) return []
  return [
    {
      kind: format,
      url,
      expectedFrames:
        typeof metadata.frame_count === "number"
          ? metadata.frame_count
          : undefined,
    },
  ]
}

function parseLayerRun(
  images: unknown[],
  metadata: RecordValue,
  partial: boolean
): ArtworkResult[] {
  const urls = images.map(imageUrl).filter((url) => url !== null)
  if (!urls.length || urls.length > MAX_LAYERS) return []
  const labels = Array.isArray(metadata.layer_names) ? metadata.layer_names : []
  const names =
    labels.length === urls.length
      ? labels.map((v) =>
          typeof v === "string" ? v.trim().slice(0, MAX_LABEL) : ""
        )
      : []
  if (metadata.layer_order === "top_first") urls.reverse()
  return [
    {
      kind: "layers",
      urls,
      names,
      partial: partial || urls.length < 2 || urls.length !== images.length,
      uncertainOrder: !["top_first", "bottom_first"].includes(
        String(metadata.layer_order)
      ),
    },
  ]
}

function outputKind(meta: RecordValue, url: string, index: number) {
  const byExtension = artworkFormat(url)
  const format = Array.isArray(meta.output_formats)
    ? meta.output_formats[index]
    : null
  if (format === "svg" || format === "gif") return format
  if (format) return null
  if (byExtension) return byExtension
  if (/\.(png|jpe?g|webp|bmp|avif)$/i.test(new URL(url).pathname)) return null
  const declared = meta.output_format
  return declared === "gif" || declared === "svg" ? declared : null
}

export function resultIdentity(result: ArtworkResult) {
  return result.kind === "layers" ? result.urls.join("\n") : result.url
}
