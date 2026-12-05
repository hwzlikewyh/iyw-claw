"use client"

import { useEffect, useRef } from "react"
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { PluginConnectorPreparationList } from "@/components/skills/market/plugin-connector-preparation"
import { PreparationSummary } from "@/components/skills/market/plugin-preparation-summary"
import { PluginRecoveryDialog } from "@/components/skills/market/plugin-recovery-dialog"
import { usePluginPreparation } from "@/components/skills/market/use-plugin-preparation"
import { usePluginMarketNavigation } from "./use-plugin-market-navigation"
import type { PluginLaunchSetup } from "./use-installed-plugin-open"

interface Props {
  setup: PluginLaunchSetup
  onClose: () => void
  onReady: () => void
}

export function PluginLaunchSetupDialog(props: Props) {
  const navigation = usePluginMarketNavigation()
  const { app, recovery } = props.setup
  if (props.setup.state === "configuration_required")
    return <ConfigurePlugin {...props} />
  return (
    <PluginRecoveryDialog
      id={app.pluginId}
      initial={recovery}
      onClose={props.onClose}
      onRecovered={props.onReady}
      onReinstall={() => navigation.openPlugin(app.pluginSlug)}
    />
  )
}

function ConfigurePlugin({ setup, onClose, onReady }: Props) {
  const state = usePluginPreparation(setup.app.pluginId, setup.conversationId)
  const resumed = useRef(false)
  const ready =
    state.view?.installedVersion === setup.app.version &&
    ["unchecked", "disabled", "permission_required"].includes(state.view.state)
  useEffect(() => {
    if (
      ready &&
      !state.busy &&
      !state.error &&
      !resumed.current &&
      setup.current()
    ) {
      resumed.current = true
      onReady()
    }
  }, [ready, state.busy, state.error, setup, onReady])
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent className="max-h-[85dvh] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{setup.app.label}</DialogTitle>
        </DialogHeader>
        <PreparationSummary state={state} contextError="" />
        <PluginConnectorPreparationList
          id={setup.app.pluginId}
          conversationId={setup.conversationId}
          state={state}
        />
      </DialogContent>
    </Dialog>
  )
}
