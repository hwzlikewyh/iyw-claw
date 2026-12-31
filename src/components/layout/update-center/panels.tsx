import { Fragment, type ReactNode } from "react"
import { Tabs } from "radix-ui"
import { Navigation } from "./toolbar"
import type { CenterView } from "./center"
import { ArrowDownToLine, Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { openSettingsWindow } from "@/lib/api"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { computerOpenPermissionSettings } from "@/lib/computer/computer-api"
import { toast } from "sonner"
import { TitleBarUpdateReleaseDetails } from "../title-bar-update-release-details"
import { getVisibleUpdate } from "../title-bar-update-model"
import {
  canUpdate,
  groupFor,
  keyFor,
  deviceLabel,
  type CenterProps,
  type Entry,
  type Group,
  type Tab,
} from "./model"
import { Shortcut, UpdateRow } from "./rows"
import type { CenterState } from "./controller"
import css from "./center.module.css"

interface Props extends CenterProps {
  close: () => void
  appProgress: (queueActive: boolean) => ReactNode
  center: CenterState
  tab: Tab
  rows: Entry[]
  busy: boolean
  select: (tab: Tab) => void
  batch: (group: Group) => void
  onOpen: (row: Entry) => void
  onAction: (row: Entry) => void
}
function SourceNotice({ tab, center }: Pick<CenterView, "tab" | "center">) {
  const t = useTranslations("UpdateCenter")
  const { failed } = center
  const sources = {
    agents: ["agent"],
    environment: ["environment", "component"],
    market: ["skill", "plugin"],
    connectors: ["connector"],
  } as const
  const names = failed
    .flatMap((section) => [...sources[section]])
    .filter((kind) =>
      tab === "overview" ? groupFor(kind) === "system" : tab === kind
    )
    .map((kind) => t(`tabs.${kind}`))
  if (!names.length) return null
  return (
    <p className={css.hint} role="status">
      {t("checkSources", { names: names.join(" / ") })}
    </p>
  )
}
export function Categories({ model }: { model: CenterView }) {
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
        {!center.checking && <SourceNotice tab={tab} center={center} />}
        {!center.checking && !center.preferences && (
          <p className={css.hint} role="status">
            {t("prefError")}
          </p>
        )}
      </Tabs.Content>
    </Tabs.Root>
  )
}
function PanelHeading({ tab, rows, busy, batch, center }: Props) {
  const t = useTranslations("UpdateCenter")
  const group =
    tab === "overview" || tab === "history" ? "system" : groupFor(tab)
  const isGroup = tab === "overview" || group === "extensions"
  const total = rows.filter(
    (row) => groupFor(row.kind) === group && canUpdate(row)
  ).length
  return (
    <div className={css.subhead}>
      <h3>{isGroup ? t(`groups.${group}`) : t(`tabs.${tab}`)}</h3>
      {isGroup && total > 1 && (
        <Button
          variant="ghost"
          size="sm"
          disabled={busy || center.checking}
          onClick={() => batch(group)}
        >
          <ArrowDownToLine />
          {t("batch", { count: total })}
        </Button>
      )}
    </div>
  )
}
function PermissionButtons() {
  const t = useTranslations("UpdateCenter")
  return (
    <div className={css.hint}>
      {t("driverAccess")}
      {(["accessibility", "screenRecording"] as const).map((permission) => (
        <Button
          key={permission}
          variant="outline"
          size="sm"
          onClick={() =>
            void computerOpenPermissionSettings(permission).catch(() =>
              toast.error(t("unavailable"))
            )
          }
        >
          {t(permission)}
        </Button>
      ))}
    </div>
  )
}
function EnvironmentSettings({ close }: { close: () => void }) {
  const t = useTranslations("UpdateCenter")
  const system = useTranslations("SystemSettings")
  const visible = useBrandVisibility()
  if (!visible("settings")) return null
  const open = async (section: "system" | "runtime-environment") => {
    try {
      await openSettingsWindow(section)
      close()
    } catch {
      toast.error(t("unavailable"))
    }
  }
  return (
    <div className="mt-3 flex flex-wrap items-center gap-2">
      <Button
        variant="outline"
        size="sm"
        onClick={() => void open("runtime-environment")}
      >
        {t("tabs.environment")}
      </Button>
      <Button variant="outline" size="sm" onClick={() => void open("system")}>
        {system("proxyTitle")}
      </Button>
    </div>
  )
}
function InventoryList(props: Props) {
  const t = useTranslations("UpdateCenter")
  const { center, rows, tab, select } = props
  const overview = tab === "overview"
  const renderRow = (row: Entry) => (
    <Fragment key={keyFor(row)}>
      <UpdateRow {...props} row={row} overview={overview} />
      {row.kind === "app" &&
        center.device?.appUpdate !== false &&
        props.appProgress(!!center.active)}
    </Fragment>
  )
  const selected = rows.filter((row) =>
    overview ? ["app", "agent"].includes(row.kind) : row.kind === tab
  )
  const empty =
    tab === "agent"
      ? "noAgent"
      : tab === "environment"
        ? "noRuntime"
        : "noComponent"
  if (!selected.length && center.checking)
    return (
      <p className={css.hint}>
        <Loader2 className="size-4 animate-spin" />
        {t("checking")}
      </p>
    )
  if (!selected.length) return <p className={css.hint}>{t(empty)}</p>
  return (
    <div className={css.list}>
      {selected.map(renderRow)}
      {overview &&
        (["environment", "component"] as const).map((kind) => {
          const items = rows.filter((row) => row.kind === kind)
          const available = items.filter(canUpdate)
          if (available.length) return available.map(renderRow)
          return items.length ? (
            <Shortcut key={kind} kind={kind} rows={items} select={select} />
          ) : null
        })}
    </div>
  )
}
function Panel(props: Props) {
  const { center, tab, update, dialog, rows } = props
  if (tab === "history")
    return (
      <TitleBarUpdateReleaseDetails
        details={dialog.details}
        update={getVisibleUpdate(update.state, dialog.details)}
      />
    )
  const facts = tab === "environment" || tab === "component"
  const permission =
    tab === "component" &&
    center.device?.os === "darwin" &&
    rows.some((row) => row.id === "cua-driver")
  return (
    <>
      <PanelHeading {...props} />
      <InventoryList {...props} />
      {facts && <p className={css.hint}>{deviceLabel(center.device)}</p>}
      {tab === "environment" && <EnvironmentSettings close={props.close} />}
      {permission && <PermissionButtons />}
    </>
  )
}
