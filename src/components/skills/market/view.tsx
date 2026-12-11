"use client"

import { useCallback, useEffect, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { isCommittedMarketPublication } from "@/lib/market-publishing"
import { notifyMarketCatalogChanged } from "@/lib/market-catalog-events"
import { useSkillMarket } from "@/hooks/use-skill-market"
import { useSkillMarketActivation } from "@/hooks/use-skill-market-activation"
import { useSkillMarketInstall } from "@/hooks/use-skill-market-install"
import { SkillMarketDetailDialog } from "@/components/skills/market/detail-dialog"
import { SkillMarketInstallPanel } from "@/components/skills/market/install-panel"
import { SkillMarketList } from "@/components/skills/market/list"
import { InstalledInventoryView } from "@/components/skills/market/installed-inventory"
import { SkillMarketToolbar } from "@/components/skills/market/toolbar"
import { marketItemReferenceTarget } from "./market-conversation-reference"
import {
  SkillMarketUploadDialog,
  type SkillMarketUploadMode,
} from "@/components/skills/market/upload-dialog"
import { PluginRemoveDialog } from "@/components/skills/market/plugin-remove-dialog"
import { ManagementDialogs } from "@/components/skills/market/management-dialogs"
import {
  useMarketViewAction,
  type MarketViewAction,
} from "./market-view-action"
import type { SkillMarketNavigationTarget } from "@/contexts/workbench-route-context"
import type { SkillMarketV2Detail, SkillMarketV2Item } from "@/lib/skill-market"
import type {
  SkillMarketAddVersionRequestV2,
  SkillMarketMetadataRequestV2,
  SkillMarketPublishRequestV2,
} from "@/lib/skill-market-source"
import { notifySkillMarketInstallationsChanged } from "@/lib/skill-market-installation-events"

export function SkillMarketView({
  navigationTarget,
  onNavigationTargetConsumed,
  onOpenConnectors,
  packageType = "skill",
  action,
}: {
  action?: MarketViewAction
  packageType?: "skill" | "plugin"
  navigationTarget: SkillMarketNavigationTarget | null
  onNavigationTargetConsumed: (requestId: number) => void
  onOpenConnectors: () => void
}) {
  const t = useTranslations("SkillMarketV2")
  const market = useSkillMarket(navigationTarget?.skillId, packageType)
  const install = useSkillMarketInstall()
  const { list, selectItem, updateQuery } = market
  const targetQueryRequestRef = useRef<number | null>(null)
  const targetLoadingRequestRef = useRef<number | null>(null)
  const targetSearchViewRef = useRef<"market" | "organization" | "mine">(
    "market"
  )
  const handledTargetRequestRef = useRef<number | null>(null)

  const [uploadOpen, setUploadOpen] = useState(false)
  const [uploadMode, setUploadMode] = useState<SkillMarketUploadMode>("publish")
  const [uploadBusy, setUploadBusy] = useState(false)
  const [detailOpen, setDetailOpen] = useState(false)
  const [pendingTarget, setPendingTarget] = useState<{
    name: string
    version: string
  } | null>(null)
  const [editTarget, setEditTarget] = useState<SkillMarketV2Detail | null>(null)
  const [deleteTarget, setDeleteTarget] = useState<SkillMarketV2Detail | null>(
    null
  )
  const [uninstallTarget, setUninstallTarget] =
    useState<SkillMarketV2Detail | null>(null)
  const [manageBusy, setManageBusy] = useState(false)
  const detailActivation = useSkillMarketActivation({
    view: market.query.view,
    detailOpen,
    detail: market.detail.value,
  })
  const inventory = detailActivation.inventory
  const inventoryView =
    packageType !== "plugin" &&
    (market.query.view === "installed" || market.query.view === "enabled")
  useMarketViewAction(action, (kind) => {
    if (kind === "upload") {
      setUploadMode("publish")
      setUploadOpen(true)
    } else market.updateQuery({ view: kind })
  })

  useEffect(() => {
    if (!navigationTarget) return
    const { requestId, skillId } = navigationTarget
    if (handledTargetRequestRef.current === requestId) return
    const item = list.items.find((candidate) => candidate.slug === skillId)
    if (item) {
      handledTargetRequestRef.current = requestId
      selectItem(item)
      setDetailOpen(true)
      onNavigationTargetConsumed(requestId)
      return
    }
    if (targetQueryRequestRef.current !== requestId) {
      targetQueryRequestRef.current = requestId
      targetSearchViewRef.current = "market"
      updateQuery({
        view: "market",
        publisher: "all",
        distribution: "all",
        compatibility: "all",
        category: null,
        sort: "recommended",
        q: skillId,
      })
      return
    }
    if (list.loading) {
      targetLoadingRequestRef.current = requestId
      return
    }
    if (targetLoadingRequestRef.current !== requestId || list.error) return

    if (targetSearchViewRef.current !== "mine") {
      const view =
        targetSearchViewRef.current === "market" ? "organization" : "mine"
      targetSearchViewRef.current = view
      targetLoadingRequestRef.current = null
      updateQuery({ view })
      return
    }

    handledTargetRequestRef.current = requestId
    onNavigationTargetConsumed(requestId)
  }, [
    list.error,
    list.items,
    list.loading,
    navigationTarget,
    onNavigationTargetConsumed,
    selectItem,
    updateQuery,
  ])

  const handlePrimaryAction = useCallback(
    (item: SkillMarketV2Item, version: string) => {
      setDetailOpen(false)
      setPendingTarget({ name: item.displayName, version })
      void install.beginResolve(item, version)
    },
    [install]
  )

  const openUpload = (mode: SkillMarketUploadMode) => {
    setUploadMode(mode)
    setUploadOpen(true)
  }

  const publish = useCallback(
    async (request: SkillMarketPublishRequestV2) => {
      setUploadBusy(true)
      try {
        await market.publish(request)
        market.updateQuery({
          view: "mine",
          publisher: "all",
          distribution: "all",
          compatibility: "all",
          category: null,
          sort: "updated",
          q: "",
        })
        notifyMarketCatalogChanged()
        toast.success(t("upload.publishSuccess"))
        setUploadOpen(false)
      } catch (error) {
        if (!isCommittedMarketPublication(error)) throw error
        market.updateQuery({
          view: "mine",
          q: "",
          category: null,
          publisher: "all",
          distribution: "all",
          compatibility: "all",
          sort: "updated",
        })
        notifyMarketCatalogChanged()
        toast.warning(t("upload.publishedRefreshPending"))
        setUploadOpen(false)
      } finally {
        setUploadBusy(false)
      }
    },
    [market, t]
  )

  const addVersion = useCallback(
    async (request: SkillMarketAddVersionRequestV2) => {
      setUploadBusy(true)
      try {
        await market.addVersion(request)
        market.refresh()
        notifyMarketCatalogChanged()
        toast.success(t("upload.publishSuccess"))
        setUploadOpen(false)
      } catch (error) {
        if (!isCommittedMarketPublication(error)) throw error
        notifyMarketCatalogChanged()
        toast.warning(t("upload.publishedRefreshPending"))
        setUploadOpen(false)
      } finally {
        setUploadBusy(false)
      }
    },
    [market, t]
  )

  const saveMetadata = useCallback(
    async (request: SkillMarketMetadataRequestV2) => {
      setManageBusy(true)
      try {
        await market.updateMetadata(request)
        notifySkillMarketInstallationsChanged()
      } finally {
        setManageBusy(false)
      }
    },
    [market]
  )

  const confirmDelete = useCallback(
    async (id: string) => {
      setManageBusy(true)
      try {
        await market.deleteSkill(id)
      } finally {
        setManageBusy(false)
      }
    },
    [market]
  )

  const confirmUninstall = useCallback(
    async (id: string) => {
      setManageBusy(true)
      try {
        await market.uninstallSkill(id)
      } finally {
        setManageBusy(false)
      }
    },
    [market]
  )

  return (
    <div className="flex h-full min-h-0 flex-col bg-background">
      <SkillMarketToolbar
        query={market.query}
        categories={market.categories}
        revision={
          inventoryView
            ? (inventory.snapshot?.revision ?? "")
            : market.list.revision
        }
        offline={market.list.offline}
        loading={inventoryView ? inventory.loading : market.list.loading}
        onQueryChange={market.updateQuery}
        onRefresh={() => {
          if (inventoryView) void inventory.refresh()
          else market.refresh()
        }}
        onUpload={() => openUpload("publish")}
      />
      <section className="min-h-0 min-w-0 flex-1">
        {inventoryView ? (
          <InstalledInventoryView
            snapshot={inventory.snapshot}
            query={market.query.q}
            enabledOnly={market.query.view === "enabled"}
            loading={inventory.loading}
            error={inventory.error}
            busyKey={inventory.busyKey}
            onRetry={() => void inventory.refresh()}
            onToggle={inventory.setActivation}
            onTakeOver={inventory.takeOver}
            onReconcile={inventory.reconcile}
          />
        ) : (
          <SkillMarketList
            items={market.list.items}
            selectedId={market.selectedId}
            loading={market.list.loading}
            error={market.list.error}
            total={market.list.total}
            {...market.pagination}
            onSelect={(item) => {
              market.selectItem(item)
              setDetailOpen(true)
            }}
            onPrimaryAction={(item) =>
              handlePrimaryAction(item, item.currentVersion.version)
            }
            onRetry={market.refresh}
          />
        )}
      </section>
      <SkillMarketDetailDialog
        open={detailOpen}
        onOpenChange={setDetailOpen}
        detail={market.detail.value}
        versions={market.versions.value}
        versionsLoading={market.versions.loading}
        selectedVersion={market.selectedVersion}
        loading={market.detail.loading}
        error={market.detail.error}
        files={market.files}
        activation={detailActivation.activation}
        activationBusy={detailActivation.activationBusy}
        activationError={detailActivation.activationError}
        onSelectVersion={market.selectVersion}
        onOpenFiles={market.openFiles}
        onRetry={market.retryDetail}
        onPrimaryAction={handlePrimaryAction}
        onToggleActivation={(enabled) => {
          void detailActivation.setEnabled(enabled).finally(market.retryDetail)
        }}
        onOpenInventory={() => {
          setDetailOpen(false)
          market.updateQuery({ view: "installed" })
        }}
        onOpenConnectors={() => {
          setDetailOpen(false)
          onOpenConnectors()
        }}
        onRetryActivation={() => void inventory.refresh()}
        onEditMetadata={(detail) => {
          setDetailOpen(false)
          setEditTarget(detail)
        }}
        onDelete={(detail) => {
          setDetailOpen(false)
          setDeleteTarget(detail)
        }}
        onUninstall={(detail) => {
          setDetailOpen(false)
          setUninstallTarget(detail)
        }}
        onRebuildArtifact={(detail, version) => {
          void market.rebuildArtifact(detail.id, version)
        }}
      />
      <SkillMarketInstallPanel
        controller={install}
        pendingTarget={pendingTarget}
        referenceTarget={
          market.detail.value?.installedVersion
            ? marketItemReferenceTarget(market.detail.value)
            : null
        }
        onOpenConnectors={onOpenConnectors}
        onInstalled={(skillId, version) => {
          market.applyInstalled(skillId, version)
          market.refresh()
          notifySkillMarketInstallationsChanged()
        }}
        onClose={() => setPendingTarget(null)}
      />
      <SkillMarketUploadDialog
        key={uploadOpen ? "open" : "closed"}
        packageType={packageType}
        open={uploadOpen}
        mode={uploadMode}
        categories={market.categories}
        targetSkillId={market.selectedId}
        busy={uploadBusy}
        onOpenChange={setUploadOpen}
        onPublish={publish}
        onAddVersion={addVersion}
      />
      {uninstallTarget?.packageType === "plugin" ? (
        <PluginRemoveDialog
          id={uninstallTarget.id}
          onClose={() => setUninstallTarget(null)}
          onRemoved={() => {
            market.applyUninstalled(uninstallTarget.id)
            market.refresh()
            inventory.refresh()
            notifySkillMarketInstallationsChanged()
          }}
          onRecovered={(version) => {
            market.applyInstalled(uninstallTarget.id, version)
            market.refresh()
            inventory.refresh()
            notifySkillMarketInstallationsChanged()
          }}
        />
      ) : null}

      <ManagementDialogs
        editTarget={editTarget}
        deleteTarget={deleteTarget}
        uninstallTarget={
          uninstallTarget?.packageType === "plugin" ? null : uninstallTarget
        }
        categories={market.categories}
        busy={manageBusy}
        onEditClose={() => setEditTarget(null)}
        onDeleteClose={() => setDeleteTarget(null)}
        onUninstallClose={() => setUninstallTarget(null)}
        onSaveMetadata={saveMetadata}
        onConfirmDelete={confirmDelete}
        onConfirmUninstall={confirmUninstall}
      />
    </div>
  )
}
