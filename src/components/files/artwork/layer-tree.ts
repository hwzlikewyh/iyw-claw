import type { PreviewLayer } from "./layer-panel"

export interface LayerRowData {
  layer: PreviewLayer
  index: number
  level: number
  folded: boolean
  muted: boolean
  hasChildren: boolean
  parent?: string
  edge?: "front" | "base"
}

export function layerRows(
  layers: PreviewLayer[],
  collapsed: ReadonlySet<string>
) {
  const ancestors: LayerRowData[] = []
  const rows: LayerRowData[] = []
  layers.forEach((layer, index) => {
    const level = layer.depth ?? 0
    while (ancestors.length && ancestors[ancestors.length - 1].level >= level)
      ancestors.pop()
    const parent = ancestors[ancestors.length - 1]
    const row: LayerRowData = {
      layer,
      index,
      level,
      folded: collapsed.has(layer.id),
      muted: !!parent && (parent.muted || !parent.layer.visible),
      parent: parent?.layer.name,
      hasChildren: (layers[index + 1]?.depth ?? 0) > level,
      edge: edgeOf(index, layers.length),
    }
    if (!ancestors.some((a) => a.folded)) rows.push(row)
    if (row.hasChildren) ancestors.push(row)
  })
  return rows
}

function edgeOf(index: number, count: number) {
  if (index === 0) return "front"
  if (index === count - 1) return "base"
}

// SVG 按绘制顺序存储，面板中保持同一组连续并将最上层置顶。
export function frontToBack(layers: PreviewLayer[]) {
  const roots: PreviewLayer[] = []
  const parents: PreviewLayer[] = []
  const children = new Map<PreviewLayer, PreviewLayer[]>()
  for (const layer of layers) {
    const level = layer.depth ?? 0
    parents.length = Math.min(parents.length, level)
    const parent = parents[parents.length - 1]
    const siblings = parent ? children.get(parent)! : roots
    siblings.push(layer)
    children.set(layer, [])
    parents.push(layer)
  }
  const ordered: PreviewLayer[] = []
  while (roots.length) {
    const next = roots.pop()!
    ordered.push(next)
    roots.push(...children.get(next)!)
  }
  return ordered
}
