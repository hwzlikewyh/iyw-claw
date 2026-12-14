"use client"

import { brandVisible, useBrandVisibility } from "@/lib/brand-visibility"
import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from "react"

/**
 * The view occupying the main content region. `"conversations"` is the default
 * workspace (folder/conversation tabs); every other id is a full-page "route"
 * rendered in place of it (see WORKBENCH_ROUTES in workbench-content.tsx).
 *
 * To add a future left-sidebar route: extend this union, register a page
 * component in WORKBENCH_ROUTES, and add a SidebarNavButton that calls
 * `setRoute("<id>")`. Nothing else needs to change.
 */
export type WorkbenchRouteId =
  | "conversations"
  | "automations"
  | "skills"
  | "resources"
  | "library"
  | "bot-groups"

export interface SkillMarketNavigationTarget {
  packageType?: "skill" | "expert" | "plugin"
  requestId: number
  skillId: string
}

interface WorkbenchRouteContextValue {
  routeId: WorkbenchRouteId
  /** Convenience for the common branch — `routeId === "conversations"`. */
  isConversations: boolean
  setRoute: (id: WorkbenchRouteId) => void
  /** Sugar for returning to the conversation workspace. */
  openConversations: () => void
  skillMarketTarget: SkillMarketNavigationTarget | null
  openSkillMarket: (
    skillId: string,
    packageType?: "skill" | "expert" | "plugin"
  ) => void
  consumeSkillMarketTarget: (requestId: number) => void
  connectorMarketRequested: boolean
  openConnectorMarket: () => void
  consumeConnectorMarket: () => void
  pluginMarketRequested: boolean
  openPluginMarket: () => void
  consumePluginMarket: () => void
}

const WorkbenchRouteContext = createContext<WorkbenchRouteContextValue | null>(
  null
)

const BOT_GROUP_ROUTE_KEY = "iyw-claw.workbench-route"

// 仅用上次选择恢复首屏，其他窗口的导航不切换本窗口。
const subscribeToInitialRoute = () => () => {}

function getStoredBotGroupRoute(): boolean {
  if (typeof window === "undefined") return false
  try {
    return window.localStorage.getItem(BOT_GROUP_ROUTE_KEY) === "bot-groups"
  } catch {
    return false
  }
}

/**
 * Drives which view fills the main content region. This mirrors the codebase's
 * lifted-state idiom (search-dialog-context): the trigger lives in the sidebar
 * (which unmounts when collapsed) while the content swap is owned by
 * WorkspaceContent — both read this single source of truth.
 *
 * Workbench route state is in-memory except for Bot groups, which restores its
 * route and selected workspace after a reload so active runs can be resumed.
 */
export function useWorkbenchRoute() {
  const ctx = useContext(WorkbenchRouteContext)
  if (!ctx) {
    throw new Error(
      "useWorkbenchRoute must be used within WorkbenchRouteProvider"
    )
  }
  return ctx
}

export function WorkbenchRouteProvider({ children }: { children: ReactNode }) {
  const visible = useBrandVisibility()
  const [selectedRoute, setRouteId] = useState<WorkbenchRouteId | null>(null)
  const restoreBotGroupsRoute = useSyncExternalStore(
    subscribeToInitialRoute,
    getStoredBotGroupRoute,
    () => false
  )
  const selected =
    selectedRoute ?? (restoreBotGroupsRoute ? "bot-groups" : "conversations")
  const routeId = visible(selected) ? selected : "conversations"
  const [skillMarketTarget, setSkillMarketTarget] =
    useState<SkillMarketNavigationTarget | null>(null)
  const skillMarketRequestIdRef = useRef(0)
  const [connectorMarketRequested, setConnectorMarketRequested] =
    useState(false)
  const [pluginMarketRequested, setPluginMarketRequested] = useState(false)
  const changeRoute = useCallback((id: WorkbenchRouteId) => {
    if (!brandVisible(id)) return
    setRouteId(id)
    try {
      if (id === "bot-groups")
        window.localStorage.setItem(BOT_GROUP_ROUTE_KEY, id)
      else window.localStorage.removeItem(BOT_GROUP_ROUTE_KEY)
    } catch {
      // Route persistence is optional.
    }
  }, [])
  const openPluginMarket = useCallback(() => {
    if (!brandVisible("skills")) return
    setPluginMarketRequested(true)
    setConnectorMarketRequested(false)
    setSkillMarketTarget(null)
    changeRoute("skills")
  }, [changeRoute])
  const consumePluginMarket = useCallback(
    () => setPluginMarketRequested(false),
    []
  )
  const openConnectorMarket = useCallback(() => {
    if (!brandVisible("skills") || !brandVisible("settings.connectors")) return
    setConnectorMarketRequested(true)
    setPluginMarketRequested(false)
    setSkillMarketTarget(null)
    changeRoute("skills")
  }, [changeRoute])
  const consumeConnectorMarket = useCallback(
    () => setConnectorMarketRequested(false),
    []
  )

  const setRoute = changeRoute
  const openConversations = useCallback(
    () => changeRoute("conversations"),
    [changeRoute]
  )
  const openSkillMarket = useCallback(
    (skillId: string, packageType: "skill" | "expert" | "plugin" = "skill") => {
      const normalized = skillId.trim()
      if (!normalized || !brandVisible("skills")) return
      setPluginMarketRequested(false)
      setConnectorMarketRequested(false)
      skillMarketRequestIdRef.current += 1
      setSkillMarketTarget({
        requestId: skillMarketRequestIdRef.current,
        skillId: normalized,
        packageType: packageType === "plugin" ? "plugin" : "skill",
      })
      changeRoute("skills")
    },
    [changeRoute]
  )
  const consumeSkillMarketTarget = useCallback((requestId: number) => {
    setSkillMarketTarget((current) =>
      current?.requestId === requestId ? null : current
    )
  }, [])

  const value = useMemo<WorkbenchRouteContextValue>(
    () => ({
      routeId,
      isConversations: routeId === "conversations",
      setRoute,
      openConversations,
      skillMarketTarget,
      openSkillMarket,
      consumeSkillMarketTarget,
      connectorMarketRequested,
      openConnectorMarket,
      consumeConnectorMarket,
      pluginMarketRequested,
      openPluginMarket,
      consumePluginMarket,
    }),
    [
      routeId,
      setRoute,
      openConversations,
      skillMarketTarget,
      openSkillMarket,
      consumeSkillMarketTarget,
      connectorMarketRequested,
      openConnectorMarket,
      consumeConnectorMarket,
      pluginMarketRequested,
      openPluginMarket,
      consumePluginMarket,
    ]
  )

  return (
    <WorkbenchRouteContext.Provider value={value}>
      {children}
    </WorkbenchRouteContext.Provider>
  )
}
