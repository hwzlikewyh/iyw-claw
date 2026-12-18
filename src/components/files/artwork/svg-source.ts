import { ArtworkError, type ArtworkSource } from "./artwork-source"
import type { PreviewLayer } from "./layer-panel"
import { svgVisibility } from "./svg-visibility"
import { frontToBack } from "./layer-tree"

const MAX_SVG_ELEMENTS = 100_000
const MAX_LAYERS = 500
const MAX_NAME = 512
const SVG_NS = "http://www.w3.org/2000/svg"
const INKSCAPE_NS = "http://www.inkscape.org/namespaces/inkscape"
const GROUP_ELEMENTS = new Set(["g", "svg"])
const STATIC_ELEMENTS = new Set([
  "title",
  "desc",
  "metadata",
  "defs",
  "symbol",
  "clippath",
  "mask",
  "pattern",
  "filter",
  "marker",
  "style",
  "lineargradient",
  "radialgradient",
])
const BLOCKED_ELEMENTS = new Set([
  "script",
  "foreignobject",
  "iframe",
  "embed",
  "object",
  "audio",
  "video",
  "animate",
  "animatemotion",
  "animatetransform",
  "set",
  "discard",
])

type SvgLayer = PreviewLayer & { node: SVGElement; style: string | null }

export function openSvg(data: ArrayBuffer): ArtworkSource {
  const text = new TextDecoder().decode(data)
  if (/<!ENTITY\b/i.test(text)) throw new ArtworkError("invalid")
  const xml = new DOMParser().parseFromString(text, "image/svg+xml")
  const root = xml.documentElement
  if (
    root.localName !== "svg" ||
    root.namespaceURI !== SVG_NS ||
    xml.querySelector("parsererror")
  )
    throw new ArtworkError("invalid")
  // 仅序列化为图片。不要把用户文档挂载到工作台 DOM。
  stripActiveContent(root)
  const layers = svgLayers(root)
  const serialize = () =>
    new Blob([new XMLSerializer().serializeToString(root)], {
      type: "image/svg+xml",
    })
  return {
    layers: frontToBack(
      layers
        .slice(0, MAX_LAYERS)
        .map(({ id, name, depth, group, visible }) => ({
          id,
          name,
          depth,
          group,
          visible,
        }))
    ),
    truncated: layers.length > MAX_LAYERS,
    render(overrides) {
      for (const layer of layers)
        applyVisibility(layer, overrides.has(layer.id))
      return serialize()
    },
  }
}

function stripActiveContent(root: Element) {
  const nodes = root.getElementsByTagName("*")
  if (nodes.length > MAX_SVG_ELEMENTS) throw new ArtworkError("limit")
  for (const node of [root, ...Array.from(nodes)]) {
    if (
      node.namespaceURI !== SVG_NS ||
      BLOCKED_ELEMENTS.has(node.localName.toLowerCase())
    ) {
      node.remove()
      continue
    }
    sanitizeAttributes(node)
    if (node.localName === "style") {
      const css = node.textContent ?? ""
      if (/@import/i.test(css)) node.remove()
      else node.textContent = filterReferences(css)
    }
  }
}

// 保留本文件内的渐变、蒙版和剪切路径，不在预览里请求外部样式资源。
function filterReferences(value: string) {
  return value.replace(/url\(([^()]*)\)/gi, (url, target: string) =>
    /^["']?#/.test(target.trim()) ? url : "none"
  )
}

function sanitizeAttributes(node: Element) {
  for (const attribute of Array.from(node.attributes)) {
    const name = attribute.localName.toLowerCase()
    const value = attribute.value.trim()
    if (name.startsWith("on") || name === "base" || name === "src")
      node.removeAttributeNode(attribute)
    else if (
      name === "href" &&
      !value.startsWith("#") &&
      !/^data:image\/(png|jpeg|gif|webp);base64,/i.test(value)
    )
      node.removeAttributeNode(attribute)
    else if (/url\(/i.test(value)) attribute.value = filterReferences(value)
  }
}

function layerName(node: SVGElement) {
  const label =
    node.getAttributeNS(INKSCAPE_NS, "label") ||
    node.getAttribute("data-name") ||
    node.getAttribute("aria-label") ||
    (node.firstElementChild?.localName === "title"
      ? node.firstElementChild.textContent
      : "")
  return (label || node.id).trim().slice(0, MAX_NAME)
}

function svgWalker(root: Element) {
  return root.ownerDocument.createTreeWalker(root, NodeFilter.SHOW_ELEMENT, {
    acceptNode: (node) =>
      STATIC_ELEMENTS.has((node as Element).localName.toLowerCase())
        ? NodeFilter.FILTER_REJECT
        : NodeFilter.FILTER_ACCEPT,
  })
}

function svgLayers(root: Element) {
  const result: SvgLayer[] = []
  const isVisible = svgVisibility(root)
  const depths = new Map<Element, number>([[root, 0]])
  const walker = svgWalker(root)
  while (walker.nextNode() && result.length <= MAX_LAYERS) {
    const node = walker.currentNode as SVGElement
    const depth = depths.get(node.parentElement ?? root) ?? 0
    const group = GROUP_ELEMENTS.has(node.localName)
    const name = layerName(node)
    const listed =
      node.parentElement === root ||
      (group &&
        (name || node.getAttributeNS(INKSCAPE_NS, "groupmode") === "layer"))
    depths.set(node, listed ? depth + 1 : depth)
    if (!listed) continue
    result.push({
      node,
      depth,
      group,
      id: String(result.length),
      name,
      visible: isVisible(node),
      style: node.getAttribute("style"),
    })
  }
  return result
}

function applyVisibility(layer: SvgLayer, changed: boolean) {
  const { node, style, visible } = layer
  if (style === null) node.removeAttribute("style")
  else node.setAttribute("style", style)
  if (!changed) return
  node.style.setProperty("display", visible ? "none" : "inline", "important")
  if (!visible) node.style.setProperty("visibility", "visible", "important")
}
