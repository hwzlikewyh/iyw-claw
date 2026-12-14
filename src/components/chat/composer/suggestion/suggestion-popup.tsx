"use client"

import {
  forwardRef,
  useCallback,
  useContext,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react"
import { createPortal } from "react-dom"
import { BookOpenText, ChevronRight } from "lucide-react"

import { cn } from "@/lib/utils"

import { GroupComposerContext } from "../group-composer-context"
import { ReferenceIcon } from "../badges/reference-badge"
import type { ReferenceAttrs } from "../types"
import type { MentionRenderState } from "./mention-suggestion"
import { placeMentionPopup } from "./popup-position"
import type {
  ReferenceSearch,
  SuggestionGroup,
  SuggestionGroupKind,
  SuggestionItem,
  SuggestionPopupHandle,
} from "./types"

const FETCH_DEBOUNCE_MS = 150

// Display order for the unified @ panel. Skills, commands and experts use
// their dedicated / and $ triggers instead of this panel.
const TAB_ORDER: readonly SuggestionGroupKind[] = [
  "artifact",
  "session",
  "agent",
  "file",
  "knowledge",
]

// English fallbacks for reference kinds; commit and skill stay here only for
// historical-reference type completeness and are not shown as tabs.
const DEFAULT_TAB_LABELS: Record<SuggestionGroupKind, string> = {
  bot: "Bot",
  artifact: "Artifacts",
  agent: "Agents",
  file: "Files",
  session: "Sessions",
  commit: "Commits",
  skill: "Skills",
  element: "Elements",
  knowledge: "Knowledge",
}

// Commit-synchronous in the browser so the panel is positioned before paint (no
// flash at a stale spot); a no-op-safe passive effect during the static-export
// prerender where `useLayoutEffect` would warn.
const useIsomorphicLayoutEffect =
  typeof window !== "undefined" ? useLayoutEffect : useEffect

/**
 * `id` of the listbox element and of each option. The editor's contentEditable
 * (which keeps DOM focus) points `aria-controls` at the listbox and
 * `aria-activedescendant` at the active option, the standard combobox pattern
 * for a popup that doesn't take focus. Option ids are namespaced by tab so the
 * id always resolves to a currently-mounted element (only the active tab's
 * options are rendered). Only one panel is open at a time, so ids never collide.
 */
export const MENTION_LISTBOX_ID = "mention-listbox"
export const mentionOptionId = (kind: SuggestionGroupKind, index: number) =>
  `mention-option-${kind}-${index}`

export interface SuggestionPopupProps {
  /** Live trigger state (query/range/caret rect). */
  state: MentionRenderState
  /** Resolves the query into grouped suggestions. Must be referentially stable. */
  search: ReferenceSearch
  /** Insert the chosen reference, replacing the trigger range. */
  onSelect: (
    reference: ReferenceAttrs,
    range: { from: number; to: number }
  ) => void
  /** Dismiss the panel without inserting. */
  onClose: () => void
  emptyLabel?: string
  loadingLabel?: string
  /** Accessible name for the listbox / tablist. */
  listboxLabel?: string
  /** Builds the live-region result count announcement. */
  countLabel?: (count: number) => string
  /** Non-selectable hint shown under a tab whose matches were capped. */
  moreLabel?: string
  /** Localized per-kind tab labels (English fallbacks apply when omitted). */
  tabLabels?: Partial<Record<SuggestionGroupKind, string>>
  /**
   * Reports the active option's element id (or null when nothing is
   * selectable), so the host can mirror it onto the editor's
   * `aria-activedescendant`. Must be referentially stable.
   */
  onActiveOptionChange?: (optionId: string | null) => void
  onKnowledgeSelect?: () => void
}

/**
 * The unified `@` panel: tabbed, keyboard-navigable suggestions positioned at
 * the caret. One tab per suggestion group; only the active tab's
 * group is shown. Keys are forwarded from the suggestion plugin via the
 * imperative handle (the editor keeps DOM focus), so selection and the active
 * tab are tracked manually rather than relying on focus-based libraries — the
 * tab strip never takes focus (`tabIndex={-1}` + mousedown `preventDefault`).
 */
export const SuggestionPopup = forwardRef<
  SuggestionPopupHandle,
  SuggestionPopupProps
>(function SuggestionPopup(
  {
    state,
    search: defaultSearch,
    onSelect,
    onClose,
    emptyLabel = "No matches",
    loadingLabel = "Searching…",
    listboxLabel = "Mentions",
    countLabel = (count) => `${count} results`,
    moreLabel = "More results — keep typing to filter",
    tabLabels: defaultLabels = DEFAULT_TAB_LABELS,
    onActiveOptionChange,
    onKnowledgeSelect,
  },
  ref
) {
  const context = useContext(GroupComposerContext)
  const scope = context?.members
  const includeStandard = context?.includeStandard
  const loadCandidates = context?.loadCandidates
  const selectItem = useCallback(
    (item: SuggestionItem) => {
      onSelect(item.reference, state.range)
      item.onInserted?.()
    },
    [onSelect, state.range]
  )
  const tabLabels = scope
    ? { ...defaultLabels, [scope.kind]: scope.label }
    : defaultLabels
  const search = useMemo<ReferenceSearch>(() => {
    if (!scope) return defaultSearch
    // 每次打开 @ 只读取一次可邀请的 Bot，继续输入时在本地过滤。
    let candidates: Promise<SuggestionItem[]> | undefined
    return async (query, signal) => {
      const term = query.trim().toLowerCase()
      const [extra, others] = await Promise.all([
        loadCandidates ? (candidates ??= loadCandidates()) : [],
        includeStandard ? defaultSearch(query, signal) : [],
      ])
      const items = [...scope.items, ...extra].filter(
        ({ reference, keywords }) =>
          [reference.label, keywords].some((value) =>
            value?.toLowerCase().includes(term)
          )
      )
      return [{ ...scope, items }, ...others]
    }
  }, [scope, defaultSearch, includeStandard, loadCandidates])
  // Results are tagged with the query they answer. While that tag doesn't match
  // the live query (initial mount, or mid-debounce after the query changed) the
  // panel is "stale": it shows loading and nothing is selectable, so Enter can
  // never insert a row from a previous query.
  const [result, setResult] = useState<{
    // null until the first fetch resolves, so results read as "stale"
    // (and the panel shows loading) before any search has answered.
    query: string | null
    groups: SuggestionGroup[]
  }>({ query: null, groups: [] })
  const [selectedIndex, setSelectedIndex] = useState(0)
  // The tab the user explicitly chose (via Tab/click), or null to auto-follow
  // the first non-empty tab. Pinning survives subsequent keystrokes within this
  // open session; reopening the panel remounts and resets it to null.
  const [pinnedTab, setPinnedTab] = useState<SuggestionGroupKind | null>(null)
  const [pos, setPos] = useState<{
    left: number
    top: number
    placement: "above" | "below"
  } | null>(null)
  const listRef = useRef<HTMLDivElement>(null)
  const stale = result.query !== state.query
  const tabs = useMemo(() => {
    const standard = TAB_ORDER.filter(
      (kind) => kind !== "knowledge" || onKnowledgeSelect
    )
    if (!scope) return standard
    return includeStandard ? [scope.kind, ...standard] : [scope.kind]
  }, [scope, includeStandard, onKnowledgeSelect])

  // Debounced, abortable fetch on every query change. All state updates run
  // inside the (async) timer callback, never synchronously in the effect body.
  useEffect(() => {
    const abort = new AbortController()
    let active = true
    const timer = setTimeout(
      () => {
        Promise.resolve(search(state.query, abort.signal))
          .then((groups) => {
            if (!active || abort.signal.aborted) return
            setResult({ query: state.query, groups })
            setSelectedIndex(0)
          })
          .catch(() => {
            if (!active || abort.signal.aborted) return
            setResult({ query: state.query, groups: [] })
            setSelectedIndex(0)
          })
      },
      state.query.trim() ? FETCH_DEBOUNCE_MS : 0
    )
    return () => {
      active = false
      abort.abort()
      clearTimeout(timer)
    }
  }, [state.query, search])

  const groupByKind = useMemo(
    () => new Map(result.groups.map((group) => [group.kind, group])),
    [result.groups]
  )
  // Auto-target the first non-empty tab (agent-first) until the user pins one,
  // so a file/session/… query never strands the user on an empty agent tab.
  const firstNonEmpty = useMemo(
    () =>
      tabs.find((kind) => (groupByKind.get(kind)?.items.length ?? 0) > 0) ??
      tabs[0],
    [groupByKind, tabs]
  )
  const activeTab = pinnedTab ?? firstNonEmpty
  const knowledgeActive =
    activeTab === "knowledge" && Boolean(onKnowledgeSelect)
  const activeGroup = useMemo(
    () => (stale ? null : (groupByKind.get(activeTab) ?? null)),
    [stale, groupByKind, activeTab]
  )
  // Only the active tab's fresh items are selectable; selection resets to 0 on
  // each fetch and on every tab switch.
  const flat = useMemo(
    () => (stale || !activeGroup ? [] : activeGroup.items),
    [stale, activeGroup]
  )

  // Scroll the active option into view (scoped to options so it never targets
  // the active tab button, which also carries an active marker via class only).
  useEffect(() => {
    listRef.current
      ?.querySelector('[role="option"][data-active="true"]')
      ?.scrollIntoView({ block: "nearest" })
  }, [selectedIndex, activeTab])

  // Mirror the active option's id to the host (→ editor `aria-activedescendant`).
  // Null while nothing is selectable (loading / no matches in the active tab).
  useEffect(() => {
    onActiveOptionChange?.(
      knowledgeActive
        ? mentionOptionId("knowledge", 0)
        : stale || flat.length === 0
          ? null
          : mentionOptionId(activeTab, selectedIndex)
    )
  }, [
    activeTab,
    selectedIndex,
    flat.length,
    stale,
    onActiveOptionChange,
    knowledgeActive,
  ])

  // Position the caret-anchored panel within the viewport. Measure the rendered
  // panel (a `visibility:hidden` box still has layout), read the *live* caret
  // rect, then clamp/flip via the pure helper. A layout effect runs before
  // paint, so the panel never flashes at a wrong spot. `state` is a fresh object
  // each keystroke and the height tracks `stale`/`flat.length`/`activeTab`, so
  // this re-anchors as the caret moves, results load, and tabs switch; resize +
  // capture-phase scroll listeners re-anchor on window resize, editor scroll, or
  // page scroll while the panel is open.
  useIsomorphicLayoutEffect(() => {
    if (typeof window === "undefined") return
    const reposition = () => {
      const panel = listRef.current
      if (!panel) return
      const rect = panel.getBoundingClientRect()
      const caret = state.getClientRect?.() ?? null
      setPos(
        placeMentionPopup(
          caret
            ? { left: caret.left, top: caret.top, bottom: caret.bottom }
            : null,
          { width: rect.width, height: rect.height },
          { width: window.innerWidth, height: window.innerHeight }
        )
      )
    }
    reposition()
    window.addEventListener("resize", reposition)
    window.addEventListener("scroll", reposition, true)
    return () => {
      window.removeEventListener("resize", reposition)
      window.removeEventListener("scroll", reposition, true)
    }
  }, [state, stale, flat.length, activeTab])

  useImperativeHandle(
    ref,
    (): SuggestionPopupHandle => ({
      onKeyDown: (event) => {
        switch (event.key) {
          case "ArrowDown":
            if (flat.length > 0) {
              setSelectedIndex((index) => (index + 1) % flat.length)
            }
            return true
          case "ArrowUp":
            if (flat.length > 0) {
              setSelectedIndex(
                (index) => (index - 1 + flat.length) % flat.length
              )
            }
            return true
          case "Tab": {
            // Tab / Shift+Tab move between tabs (pinning the choice); Enter still
            // selects. Wraps around the visible tabs.
            const dir = event.shiftKey ? -1 : 1
            const at = tabs.indexOf(activeTab)
            setPinnedTab(tabs[(at + dir + tabs.length) % tabs.length])
            setSelectedIndex(0)
            return true
          }
          case "Enter": {
            if (knowledgeActive) {
              onKnowledgeSelect?.()
              return true
            }
            const chosen = flat[selectedIndex]
            if (chosen) selectItem(chosen)
            // No fresh row (still loading, or empty tab): consume without
            // inserting or submitting. Escape dismisses the panel.
            return true
          }
          case "Escape":
            onClose()
            return true
          default:
            return false
        }
      },
    }),
    [
      flat,
      selectedIndex,
      activeTab,
      selectItem,
      onClose,
      tabs,
      knowledgeActive,
      onKnowledgeSelect,
    ]
  )

  const activeLabel = tabLabels[activeTab] ?? DEFAULT_TAB_LABELS[activeTab]
  const truncated = !stale && activeGroup?.truncated === true
  const liveStatus = knowledgeActive
    ? activeLabel
    : stale
      ? loadingLabel
      : flat.length === 0
        ? `${activeLabel}: ${emptyLabel}`
        : truncated
          ? `${activeLabel}: ${countLabel(flat.length)} ${moreLabel}`
          : `${activeLabel}: ${countLabel(flat.length)}`

  return createPortal(
    <div
      style={{
        position: "fixed",
        left: pos?.left ?? 0,
        top: pos?.top ?? 0,
        // Hidden until the first measure positions it (avoids a flash at 0,0).
        visibility: pos ? "visible" : "hidden",
        zIndex: 50,
      }}
      data-placement={pos?.placement}
    >
      <div
        ref={listRef}
        data-testid="mention-popup"
        // Cap to the viewport (minus the 8px×2 edge margin = 1rem) so the panel
        // always fits on small windows; the tab strip stays pinned and only the
        // option list scrolls. The positioner clamps placement, this bounds size.
        className="flex max-h-[min(18rem,calc(100dvh_-_1rem))] w-80 max-w-[calc(100vw_-_1rem)] flex-col overflow-hidden rounded-xl border border-border bg-popover text-popover-foreground shadow-lg"
      >
        {/* Tab strip: pointer-/key-driven only (tabIndex=-1 keeps editor focus).
            Each tab controls the single listbox below (no role=tabpanel, which
            cannot legally wrap a listbox). */}
        <div
          role="tablist"
          aria-label={listboxLabel}
          aria-orientation="horizontal"
          className="flex shrink-0 gap-0.5 overflow-x-auto border-b border-border p-1"
        >
          {tabs.map((kind) => {
            const isActive = kind === activeTab
            const count = stale ? 0 : (groupByKind.get(kind)?.items.length ?? 0)
            return (
              <button
                key={kind}
                type="button"
                role="tab"
                tabIndex={-1}
                aria-selected={isActive}
                aria-controls={MENTION_LISTBOX_ID}
                // mousedown only prevents the focus shift (keeps the editor
                // focused so aria-activedescendant stays valid); the switch runs
                // on click so AT / synthetic activation (which fires click, not
                // mousedown) works too.
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => {
                  setPinnedTab(kind)
                  setSelectedIndex(0)
                }}
                className={cn(
                  "flex shrink-0 items-center gap-1 rounded-md px-2 py-1 text-xs font-medium",
                  isActive
                    ? "bg-accent text-accent-foreground"
                    : "text-muted-foreground hover:bg-accent/50"
                )}
              >
                <span>{tabLabels[kind] ?? DEFAULT_TAB_LABELS[kind]}</span>
                {!stale && count > 0 && (
                  <span className="rounded bg-muted px-1 text-[0.7rem] tabular-nums text-muted-foreground">
                    {count}
                  </span>
                )}
              </button>
            )
          })}
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-1">
          {/* Status text lives *outside* the listbox: a listbox may only own
              options. (The sr-only live region below announces it to AT.) */}
          {knowledgeActive ? null : stale ? (
            <div className="px-2 py-3 text-sm text-muted-foreground">
              {loadingLabel}
            </div>
          ) : flat.length === 0 ? (
            <div className="px-2 py-3 text-sm text-muted-foreground">
              {emptyLabel}
            </div>
          ) : null}
          {/* Always rendered (even empty) so the editor's `aria-controls` target
              always resolves; holds only option children for the active tab. */}
          <div
            id={MENTION_LISTBOX_ID}
            role="listbox"
            aria-label={`${listboxLabel}: ${activeLabel}`}
          >
            {knowledgeActive && (
              <button
                type="button"
                role="option"
                aria-selected="true"
                id={mentionOptionId("knowledge", 0)}
                className="flex w-full items-center gap-2 rounded-md px-2 py-3 text-left text-sm hover:bg-accent"
                onMouseDown={(event) => event.preventDefault()}
                onClick={onKnowledgeSelect}
              >
                <BookOpenText aria-hidden="true" className="size-4 shrink-0" />
                <span className="flex-1">{activeLabel}</span>
                <ChevronRight aria-hidden="true" className="size-3.5" />
              </button>
            )}
            {!stale &&
              activeGroup?.items.map((item, index) => {
                const active = index === selectedIndex
                return (
                  <button
                    key={`${activeGroup.kind}:${item.reference.id}`}
                    type="button"
                    id={mentionOptionId(activeGroup.kind, index)}
                    role="option"
                    aria-selected={active}
                    data-active={active}
                    className={cn(
                      "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm",
                      active
                        ? "bg-accent text-accent-foreground"
                        : "hover:bg-accent/50"
                    )}
                    onMouseDown={(event) => {
                      // Keep editor focus; insert on click.
                      event.preventDefault()
                      selectItem(item)
                    }}
                    onMouseEnter={() => setSelectedIndex(index)}
                  >
                    <ReferenceIcon data={item.reference} variant="option" />
                    <span
                      className="flex-1 truncate"
                      title={item.reference.label || item.reference.id}
                    >
                      {item.reference.label || item.reference.id}
                    </span>
                    {item.detail && (
                      <span
                        className="max-w-[10rem] truncate text-xs text-muted-foreground"
                        title={item.detail}
                      >
                        {item.detail}
                      </span>
                    )}
                  </button>
                )
              })}
          </div>
          {truncated && (
            // aria-hidden: a visual "refine" affordance, not an option — keeps
            // the listbox owning only options (the live region conveys
            // truncation to AT). Never enters `flat`, so Enter can't select it.
            <div
              aria-hidden
              className="px-2 py-1 text-xs italic text-muted-foreground"
            >
              {moreLabel}
            </div>
          )}
        </div>
      </div>
      {/* Announce loading / active tab + result count / empty state to screen
          readers; the listbox keeps no focus, so AT relies on this live region. */}
      <div role="status" aria-live="polite" className="sr-only">
        {liveStatus}
      </div>
    </div>,
    document.body
  )
})
