// Illustrator 常以 .st0 等样式类保存隐藏状态。样式表仅用于解析，始终不挂到页面。
const MAX_STYLE_CHARS = 1024 * 1024
const MAX_RULES = 1024
const SIMPLE_SELECTOR = /^(?:[.#][\w-]+|[a-zA-Z]+)$/

interface VisibilityRule {
  selector: string
  style: CSSStyleDeclaration
  weight: number
}

function visibilityRules(root: Element) {
  const rules: VisibilityRule[] = []
  if (
    typeof CSSStyleSheet === "undefined" ||
    !CSSStyleSheet.prototype.replaceSync
  )
    return rules
  const sheet = new CSSStyleSheet()
  let budget = MAX_STYLE_CHARS
  for (const style of root.querySelectorAll("style")) {
    const css = style.textContent ?? ""
    budget -= css.length
    if (budget < 0) break
    if (!/display|visibility/i.test(css)) continue
    sheet.replaceSync(css)
    for (const rule of sheet.cssRules) {
      if (!(rule instanceof CSSStyleRule)) continue
      appendRules(rule, rules)
      if (rules.length >= MAX_RULES) return rules
    }
  }
  return rules
}

function appendRules(rule: CSSStyleRule, rules: VisibilityRule[]) {
  const { style } = rule
  if (!style.display && !style.visibility) return
  for (const text of rule.selectorText.split(",")) {
    const selector = text.trim()
    if (!SIMPLE_SELECTOR.test(selector)) continue
    const weight = selector.startsWith("#")
      ? 3
      : selector.startsWith(".")
        ? 2
        : 1
    rules.push({ selector, style, weight })
    if (rules.length >= MAX_RULES) break
  }
}

function resolveProperty(
  node: SVGElement,
  rules: VisibilityRule[],
  property: "visibility" | "display"
) {
  let value = node.getAttribute(property)
  let priority = 0
  const inline = 4
  const apply = (style: CSSStyleDeclaration, weight: number) => {
    if (!style[property]) return
    const important = style.getPropertyPriority(property) === "important"
    const rank = important ? inline + weight : weight
    if (rank < priority) return
    priority = rank
    value = style[property]
  }
  for (const rule of rules) apply(rule.style, rule.weight)
  apply(node.style, inline)
  return value?.trim().toLowerCase()
}

export function svgVisibility(root: Element) {
  const rules = visibilityRules(root)
  return (node: SVGElement) => {
    const matched = rules.filter(({ selector }) => node.matches(selector))
    const display = resolveProperty(node, matched, "display")
    const visibility = resolveProperty(node, matched, "visibility")
    return (
      display !== "none" && visibility !== "hidden" && visibility !== "collapse"
    )
  }
}
