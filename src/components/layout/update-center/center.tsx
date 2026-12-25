"use client"

import { useState, type ReactNode } from "react"
import { Tabs } from "radix-ui"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { DialogContent } from "@/components/ui/dialog"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { getAppUpdateState, usesTauriUpdater } from "@/lib/updater"
import { useUpdateCenter, type CenterState } from "./controller"
import {
  appRow,
  canUpdate,
  groupFor,
  keyFor,
  type CenterProps,
  type Entry,
  type Tab,
} from "./model"
import { Confirm, Detail, Repair } from "./dialogs"
import { Settings } from "./settings"
import { Panel } from "./panels"
import { visibleTabs, Navigation, Header, Footer } from "./toolbar"
import css from "./center.module.css"

interface Props extends CenterProps {
  close: () => void
  appDetails: ReactNode
  appProgress: ReactNode
}
export type Popup =
  | { view: "settings" | "repair" }
  | { view: "confirm"; rows: Entry[] }
  | { view: "detail"; row: Entry }
  | null
async function startApp(update: Props["update"], row: Entry) {
  if (usesTauriUpdater()) {
    const live = await getAppUpdateState()
    if (
      live.version !== row.version ||
      live.releaseId !== row.releaseId ||
      !["ready_to_install", "available"].includes(live.status)
    )
      throw new Error("changed")
  }
  await update.startUpdate()
}
function useActions(
  props: Props,
  center: CenterState,
  setPopup: (p: Popup) => void
) {
  const route = useWorkbenchRoute()
  const t = useTranslations("UpdateCenter")
  const run = async (rows: Entry[]) => {
    setPopup(null)
    try {
      const ok = await center.controller.run(rows, (row) =>
        startApp(props.update, row)
      )
      if (!ok) toast.error(t("partial"))
      else if (!rows.some((row) => row.kind === "app"))
        toast.success(t("updated"))
    } catch {
      toast.error(t("changed"))
      void center.controller.check()
    }
  }
  const action = (row: Entry) => {
    if (row.status === "review") {
      setPopup(null)
      props.close()
      if (row.kind === "connector") route.openConnectorMarket()
      else if (row.slug)
        route.openSkillMarket(
          row.slug,
          row.kind === "plugin" ? "plugin" : "skill"
        )
      else route.openPluginMarket()
    } else if (row.status === "repair") setPopup({ view: "repair" })
    else if (row.status === "optional")
      void center.controller
        .optional(row)
        .catch(() => toast.error(t("installFailure")))
    else if (row.status === "restart") void props.update.restart()
    else if (canUpdate(row)) setPopup({ view: "confirm", rows: [row] })
    else setPopup({ view: "detail", row })
  }
  return { action, run }
}
interface OverlayProps {
  popup: Popup
  close: () => void
  center: CenterState
  actions: ReturnType<typeof useActions>
  busy: boolean
  appDetails: ReactNode
}
function Overlay(props: OverlayProps) {
  const { popup, close, center, actions, busy } = props
  if (!popup) return null
  if (popup.view === "confirm")
    return (
      <Confirm
        rows={popup.rows}
        busy={busy}
        submit={(rows) => void actions.run(rows)}
        close={close}
      />
    )
  if (popup.view === "repair")
    return (
      <Repair close={close} onDone={() => void center.controller.check()} />
    )
  if (popup.view === "settings" && center.preferences)
    return (
      <Settings
        center={center}
        preferences={center.preferences}
        close={close}
      />
    )
  if (popup.view !== "detail") return null
  return <ItemDetails {...props} row={popup.row} />
}
function ItemDetails(props: OverlayProps & { row: Entry }) {
  const { row, center, busy, close, actions, appDetails } = props
  const t = useTranslations("UpdateCenter")
  const actionable =
    row.kind !== "app" && (canUpdate(row) || row.status === "review") && !busy
  return (
    <Detail
      row={row}
      close={close}
      action={actionable ? () => actions.action(row) : undefined}
    >
      {center.errors[keyFor(row)] && (
        <p className="text-sm text-destructive" role="alert">
          {center.errors[keyFor(row)]}
        </p>
      )}
      {row.kind === "app" &&
        (center.device?.appUpdate === false ? (
          <p>{t("appManaged")}</p>
        ) : (
          appDetails
        ))}
    </Detail>
  )
}
function useCenterView(props: Props) {
  const { update, dialog } = props
  const center = useUpdateCenter(props.open)
  const [current, select] = useState<Tab>("overview")
  const [popup, setPopup] = useState<Popup>(null)
  const actions = useActions(props, center, setPopup)
  const rows = [appRow(props, center.device), ...center.rows]
  const tab = visibleTabs(rows).includes(current) ? current : "overview"
  const checking =
    dialog.checking || center.checking || update.state.status === "checking"
  const busy =
    !!center.active ||
    (update.isBusy &&
      !["checking", "downloading", "verifying"].includes(update.state.status))
  const check = () => {
    void dialog.runCheck()
    void center.controller.check()
  }
  const batch = (group: "system" | "extensions") =>
    setPopup({
      view: "confirm",
      rows: rows.filter(
        (row) => canUpdate(row) && groupFor(row.kind) === group
      ),
    })
  return {
    props,
    update,
    center,
    tab,
    select,
    popup,
    setPopup,
    actions,
    rows,
    checking,
    busy,
    check,
    batch,
  }
}
type CenterView = ReturnType<typeof useCenterView>
function Categories({ model }: { model: CenterView }) {
  const { props, tab, select, rows, center, busy, batch, setPopup, actions } =
    model
  const t = useTranslations("UpdateCenter")
  return (
    <Tabs.Root
      value={tab}
      onValueChange={(v) => select(v as Tab)}
      className="flex min-h-0 flex-col"
    >
      <Navigation rows={rows} />
      <Tabs.Content key={tab} value={tab} className={css.panel}>
        <Panel
          {...props}
          tab={tab}
          select={select}
          rows={rows}
          center={center}
          busy={busy}
          batch={batch}
          onOpen={(row) => setPopup({ view: "detail", row })}
          onAction={actions.action}
        />
        {tab === "overview" && props.appProgress}
        {!center.checking && center.failed.length > 0 && (
          <p className={css.hint} role="status">
            {t("checkFailed")}
          </p>
        )}
        {!center.checking && !center.preferences && (
          <p className={css.hint} role="status">
            {t("prefError")}
          </p>
        )}
      </Tabs.Content>
    </Tabs.Root>
  )
}
export function UpdateCenter(props: Props) {
  const model = useCenterView(props)
  const {
    select,
    setPopup,
    rows,
    check,
    checking,
    busy,
    update,
    center,
    popup,
    actions,
  } = model
  return (
    <DialogContent
      className={css.center}
      closeButtonClassName="top-3.5 right-4"
      onCloseAutoFocus={() => {
        select("overview")
        setPopup(null)
      }}
    >
      <Header
        count={rows.filter(canUpdate).length}
        check={check}
        checking={checking}
        disabled={busy || update.isBusy}
      />
      <Categories model={model} />
      <Footer
        center={center}
        rows={rows}
        busy={busy || checking}
        onPopup={setPopup}
      />
      <Overlay
        center={center}
        popup={props.open ? popup : null}
        close={() => setPopup(null)}
        actions={actions}
        busy={busy}
        appDetails={props.appDetails}
      />
    </DialogContent>
  )
}
