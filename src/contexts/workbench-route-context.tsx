"use client"

import { brandVisible, useBrandVisibility } from "@/lib/brand-visibility"
import {
  createContext,
  useEffect,
  useCallback,
  useContext,
  useMemo,
  useRef,
  useState,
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

/**
 * Drives which view fills the main content region. This mirrors the codebase's
 * lifted-state idiom (search-dialog-context): the trigger lives in the sidebar
 * (which unmounts when collapsed) while the content swap is owned by
 * WorkspaceContent — both read this single source of truth.
 *
 * State is in-memory only: a reload lands back on the conversation workspace.
 * That is deliberate; static export rules out URL route segments, and the
 * established pattern here is in-memory context rather than query params.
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
  const [selectedRoute, setRouteId] = useState<WorkbenchRouteId>("conversations")
  const routeId = visible(selectedRoute) ? selectedRoute : "conversations"
  useEffect(() => {
    if (routeId !== selectedRoute) setRouteId("conversations")
  }, [selectedRoute, routeId])
  const [skillMarketTarget, setSkillMarketTarget] =
    useState<SkillMarketNavigationTarget | null>(null)
  const skillMarketRequestIdRef = useRef(0)
  const [connectorMarketRequested, setConnectorMarketRequested] =
    useState(false)
  const [pluginMarketRequested, setPluginMarketRequested] = useState(false)
  const openPluginMarket = useCallback(() => {
    if (!brandVisible("skills")) return
    setPluginMarketRequested(true)
    setConnectorMarketRequested(false)
    setSkillMarketTarget(null)
    setRouteId("skills")
  }, [])
  const consumePluginMarket = useCallback(
    () => setPluginMarketRequested(false),
    []
  )
  const openConnectorMarket = useCallback(() => {
    if (!brandVisible("skills") || !brandVisible("settings.connectors")) return
    setConnectorMarketRequested(true)
    setPluginMarketRequested(false)
    setSkillMarketTarget(null)
    setRouteId("skills")
  }, [])
  const consumeConnectorMarket = useCallback(
    () => setConnectorMarketRequested(false),
    []
  )

  const setRoute = useCallback((id: WorkbenchRouteId) => { if (brandVisible(id)) setRouteId(id) }, [])
  const openConversations = useCallback(() => setRouteId("conversations"), [])
  const openSkillMarket = useCallback(
    (skillId: string, packageType: "skill" | "expert" | "plugin" = "skill") => {
      const normalized = skillId.trim()
      if (!normalized || !brandVisible("skills")) return
      setPluginMarketRequested(false)
      setConnectorMarketRequested(false)
      skillMarketRequestIdRef.current += 1
      setSkillMarketTarget({
        packageType: packageType === "plugin" ? "plugin" : "skill",
        requestId: skillMarketRequestIdRef.current,
        skillId: normalized,
      })
      setRouteId("skills")
    },
    []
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
