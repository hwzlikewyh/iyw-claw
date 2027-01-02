// 定时采集和手动补采使用相同的主评论上限、楼中楼归属和去重规则。
function selectCommentRows(rows, { seen, parent, existing = [] }, { limit, sub }) {
  const unique = new Map()
  const saved = new Set(existing.map((row) => row.id))
  for (const row of rows) {
    if (!saved.has(row.id) && !seen.has(row.id) && !unique.has(row.id)) unique.set(row.id, row)
  }
  const fresh = [...unique.values()]
  if (parent) return fresh.filter((row) => row.id !== parent).map((row) => ({ ...row, parent }))
  const roots = fresh.filter((row) => !row.parent).slice(0, Math.max(0, limit - seen.size))
  if (!sub) return roots
  const ids = new Set([...seen, ...roots.map((row) => row.id)])
  for (const row of existing) if (!row.parent) ids.add(row.id)
  return [...roots, ...fresh.filter((row) => ids.has(row.parent))]
}

if (typeof module !== "undefined") module.exports = { selectCommentRows }
