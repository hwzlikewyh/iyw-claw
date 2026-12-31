"use client"

import { useState, type ReactNode } from "react"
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
import { Confirm, Detail, Repair, Layer } from "./dialogs"
import { actionLabel } from "./rows"
import { Settings } from "./settings"
import { Categories } from "./panels"
import { visibleTabs, Header, Footer } from "./toolbar"
import css from "./center.module.css"

interface Props extends CenterProps {
  close: () => void
  appPrompt: ReactNode
  appDetails: (queueActive: boolean) => ReactNode
  appProgress: (queueActive: boolean) => ReactNode
}
export type Popup =
  | { view: "settings" | "repair" }
  | { view: "confirm"; rows: Entry[] }
  | { view: "detail"; row: Entry }
  | null
class ChangedOffer extends Error {}
async function startApp(update: Props["update"], row: Entry) {
  if (usesTauriUpdater()) {
    const live = await getAppUpdateState()
    if (
      live.version !== row.version ||
      live.releaseId !== row.releaseId ||
      live.channel !== row.channel ||
      !["ready_to_install", "available", "error"].includes(live.status)
    )
      throw new ChangedOffer()
  }
  return update.startUpdate()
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
      if (ok === null) return
      if (!ok) toast.error(t("partial"))
      else if (!rows.some((row) => row.kind === "app"))
        toast.success(t("updated"))
    } catch (error) {
      toast.error(t(error instanceof ChangedOffer ? "changed" : "startFailed"))
      if (error instanceof ChangedOffer) void props.dialog.runCheck()
    }
  }
  const action = (row: Entry) => {
    if (row.kind === "app" && row.status === "failed" && !row.version) {
      setPopup(null)
      void props.dialog.runCheck()
    } else if (row.status === "review") {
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
  rows: Entry[]
  close: () => void
  center: CenterState
  actions: ReturnType<typeof useActions>
  busy: boolean
  appDetails: ReactNode
  runCheck: Props["dialog"]["runCheck"]
}
function Overlay(props: OverlayProps) {
  const { popup, close, center, actions, busy } = props
  const t = useTranslations("UpdateCenter")
  if (!popup) return null
  const current = new Map(props.rows.map((row) => [keyFor(row), row]))
  const detail =
    popup.view === "detail"
      ? props.rows.find(
          (row) => row.kind === popup.row.kind && row.id === popup.row.id
        )
      : null
  const changed =
    popup.view === "confirm" &&
    popup.rows.some((row) => {
      const live = current.get(keyFor(row))
      return !live || !canUpdate(live)
    })
  if ((popup.view === "detail" && !detail) || changed)
    return (
      <Layer title={t("title")} close={close}>
        <p role="status" className="text-sm">
          {t("changed")}
        </p>
      </Layer>
    )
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
        runCheck={props.runCheck}
        close={close}
      />
    )
  if (popup.view !== "detail") return null
  return detail ? <ItemDetails {...props} row={detail} /> : null
}
function ItemDetails(props: OverlayProps & { row: Entry }) {
  const { row, center, busy, close, actions, appDetails } = props
  const t = useTranslations("UpdateCenter")
  const actionable = actionLabel(row) !== "details" && !busy
  return (
    <Detail
      row={center.errors[keyFor(row)] ? { ...row, status: "failed" } : row}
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
  const t = useTranslations("UpdateCenter")
  const [current, select] = useState<Tab>("overview")
  const [popup, setPopup] = useState<Popup>(null)
  const actions = useActions(props, center, setPopup)
  const rows = [appRow(props, center.device), ...center.rows]
  const tab = visibleTabs(rows).includes(current) ? current : "overview"
  const checking =
    dialog.checking || center.checking || update.state.status === "checking"
  const busy =
    checking ||
    !!center.active ||
    (update.isBusy &&
      !["checking", "downloading", "verifying"].includes(update.state.status))
  const check = () => {
    if (center.device?.appUpdate !== false) void dialog.runCheck()
    void center.controller.check().then((failed) => {
      if (failed?.length) toast.warning(t("checkFailed"))
    })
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
export type CenterView = ReturnType<typeof useCenterView>
export function UpdateCenter(props: Props) {
  const model = useCenterView(props)
  const { setPopup, rows, checking, busy, update, center, popup } = model
  return (
    <DialogContent
      className={css.center}
      closeButtonClassName="top-3.5 right-4"
      onCloseAutoFocus={() => {
        model.select("overview")
        setPopup(null)
      }}
    >
      <Header
        count={rows.filter(canUpdate).length}
        check={model.check}
        checking={checking}
        disabled={
          busy || update.isBusy || update.state.status === "waiting_for_tasks"
        }
      />
      <Categories model={model} />
      <Footer
        center={center}
        rows={rows}
        busy={busy || checking}
        onPopup={setPopup}
      />
      <Overlay
        rows={rows}
        center={center}
        popup={props.open ? popup : null}
        close={() => setPopup(null)}
        actions={model.actions}
        busy={busy}
        appDetails={props.appDetails(!!center.active)}
        runCheck={props.dialog.runCheck}
      />
      {!popup &&
        !center.active &&
        center.device?.appUpdate !== false &&
        props.appPrompt}
    </DialogContent>
  )
}
