"use client"

import { Suspense } from "react"
import { useSearchParams } from "next/navigation"
import {
  IywAccountProvider,
  useIywAccount,
} from "@/contexts/iyw-account-context"
import { WorkbenchRouteProvider } from "@/contexts/workbench-route-context"
import { StartupLoginGate } from "@/components/account/startup-login-gate"
import { SkillMarketPage } from "@/components/skills/skill-market-page"
import { CapabilityMarketShell } from "@/components/skills/market/capability-market-shell"
import { AppToaster } from "@/components/ui/app-toaster"

function Market() {
  const { status } = useIywAccount()
  const requested = useSearchParams().get("section")
  const section =
    requested === "connectors" || requested === "plugins" ? requested : "all"
  if (status === "checking") return <MarketLoading />
  return (
    <StartupLoginGate>
      {status === "authenticated" && (
        <div className="fixed inset-0 motion-safe:animate-in motion-safe:fade-in-0 motion-safe:duration-150">
          <WorkbenchRouteProvider>
            <SkillMarketPage initialSection={section} />
          </WorkbenchRouteProvider>
          <AppToaster />
        </div>
      )}
    </StartupLoginGate>
  )
}

function MarketLoading() {
  return (
    <div inert aria-busy="true" className="fixed inset-0">
      <CapabilityMarketShell
        activeSection="all"
        onSectionChange={() => {}}
        onAction={() => {}}
      >
        <div className="mt-5 h-36 animate-pulse rounded-lg bg-muted" />
      </CapabilityMarketShell>
    </div>
  )
}

export default function NativeMarketPage() {
  return (
    <IywAccountProvider>
      <Suspense fallback={<MarketLoading />}>
        <Market />
      </Suspense>
    </IywAccountProvider>
  )
}
