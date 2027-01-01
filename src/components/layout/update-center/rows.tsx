import {
  ArrowRight,
  Boxes,
  Cable,
  ChevronRight,
  CircleAlert,
  CircleCheck,
  FileText,
  GitBranch,
  Globe,
  Hexagon,
  Loader2,
  MonitorCog,
  Puzzle,
  SquareTerminal,
} from "lucide-react"
import { useTranslations } from "next-intl"
import Image from "next/image"
import { AgentIcon } from "@/components/agent-icon"
import { Button } from "@/components/ui/button"
import { APP_LOGO } from "@/lib/brand"
import { isAgentType } from "@/lib/types"
import {
  canUpdate,
  deviceLabel,
  keyFor,
  marketBlock,
  rowName,
  versionText,
  type Entry,
  type Tab,
} from "./model"
import type { CenterState } from "./controller"
import css from "./rows.module.css"

const componentIcons = {
  office: FileText,
  node: Hexagon,
  git: GitBranch,
  uv: SquareTerminal,
  chromix: Globe,
  browser: Globe,
  "agent-browser": Globe,
  "cua-driver": MonitorCog,
  environment: SquareTerminal,
}
export function useName() {
  const t = useTranslations("UpdateCenter")
  return (row: Entry) => {
    if (!row.name && (row.kind === "plugin" || row.kind === "skill"))
      return row.slug || t(`tabs.${row.kind}`)
    if (row.kind === "environment" || row.kind === "component") {
      if (Object.prototype.hasOwnProperty.call(componentIcons, row.id))
        return t(`name.${row.id as keyof typeof componentIcons}`)
    }
    return rowName(row)
  }
}
export function Glyph({ row }: { row: Entry }) {
  if (row.kind === "app")
    return (
      <Image
        unoptimized
        src={APP_LOGO}
        alt=""
        width={26}
        height={26}
        className="size-[26px] rounded-[7px]"
      />
    )
  if (row.kind === "agent" && isAgentType(row.id))
    return <AgentIcon agentType={row.id} className="size-[25px]" />
  const Icon = {
    plugin: Puzzle,
    connector: Cable,
    skill: FileText,
    agent: Boxes,
    environment: SquareTerminal,
    component: Boxes,
  }[row.kind]
  const ComponentIcon =
    componentIcons[row.id as keyof typeof componentIcons] ?? Icon
  return row.kind === "component" || row.kind === "environment" ? (
    <ComponentIcon />
  ) : (
    <Icon />
  )
}
export function RowStatus({
  status,
  row,
}: {
  status: Entry["status"]
  row?: Entry
}) {
  const t = useTranslations("UpdateCenter")
  const reason = status === "incompatible" && row && marketBlock(row)
  const check = ["ready", "downloaded", "current"].includes(status)
  const spin = ["installing", "downloading", "checking", "verifying"].includes(
    status
  )
  const warn = ["incompatible", "repair", "failed", "review"].includes(status)
  return (
    <span className={css.status}>
      {check && (
        <CircleCheck className="text-emerald-600 dark:text-emerald-400" />
      )}
      {spin && <Loader2 className="animate-spin" />}
      {warn && <CircleAlert className="text-amber-600 dark:text-amber-400" />}
      {reason ? t(`marketStatus.${reason}`) : t(`status.${status}`)}
    </span>
  )
}
interface RowProps {
  row: Entry
  center: CenterState
  overview?: boolean
  busy: boolean
  onOpen: (row: Entry) => void
  onAction: (row: Entry) => void
}
export function actionLabel(row: Entry) {
  if (row.status === "failed") return "retry"
  if (canUpdate(row)) return "update"
  if (row.status === "optional") return "install"
  if (row.status === "review") return "review"
  if (row.status === "restart") return "restart"
  if (row.status === "repair") return "repair"
  return "details"
}
function Versions({ row }: { row: Entry }) {
  const showNext =
    row.version &&
    row.version !== row.installed &&
    (canUpdate(row) ||
      marketBlock(row) ||
      [
        "pending",
        "review",
        "restart",
        "waiting",
        "external",
        "downloading",
        "verifying",
        "installing",
      ].includes(row.status))
  return (
    <div className={css.versions} dir="ltr">
      <span title={row.installed}>{versionText(row.installed)}</span>
      {showNext && (
        <>
          <ArrowRight aria-hidden />
          <strong title={row.version}>{versionText(row.version)}</strong>
        </>
      )}
    </div>
  )
}
export function UpdateRow(props: RowProps) {
  const { row, center, overview, busy, onOpen, onAction } = props
  const t = useTranslations("UpdateCenter")
  const name = useName()(row)
  const id = keyFor(row)
  const label = center.errors[id] && canUpdate(row) ? "retry" : actionLabel(row)
  const working = center.active === id && row.kind !== "app"
  const status = center.errors[id]
    ? "failed"
    : working
      ? "installing"
      : row.status
  const hint =
    marketBlock(row) === "version"
      ? t("marketMinimum", { minimum: versionText(row.note ?? "") })
      : row.kind === "app"
        ? deviceLabel(center.device)
        : row.kind === "agent" && overview
          ? t("tabs.agent")
          : null
  return (
    <div
      className={css.row}
      data-extension={
        ["skill", "connector", "plugin"].includes(row.kind) || undefined
      }
    >
      <Glyph row={row} />
      <div className={css.name}>
        <button
          type="button"
          onClick={() => onOpen(row)}
          title={name}
          aria-label={t("detailsFor", { name })}
        >
          {name}
        </button>
        {hint && <small title={hint}>{hint}</small>}
      </div>
      <Versions row={row} />
      <RowStatus status={status} row={row} />
      <div className={css.action}>
        <Button
          size="sm"
          variant="outline"
          disabled={(busy && label !== "details") || working}
          onClick={() => onAction(row)}
          aria-label={label === "update" ? t("updateFor", { name }) : undefined}
        >
          {t(label)}
        </Button>
      </div>
    </div>
  )
}
export function Shortcut({
  kind,
  rows,
  select,
}: {
  kind: "environment" | "component"
  rows: Entry[]
  select: (tab: Tab) => void
}) {
  const t = useTranslations("UpdateCenter")
  const name = useName()
  const repair = rows.some((row) => row.status === "repair")
  const healthy =
    rows.length > 0 &&
    rows.every((row) => row.status === "ready" || row.status === "current")
  const Icon = kind === "environment" ? SquareTerminal : Boxes
  return (
    <button type="button" className={css.shortcut} onClick={() => select(kind)}>
      <Icon />
      <span className={css.name}>
        {t(`tabs.${kind}`)}
        <small>{[...new Set(rows.map(name))].join(" · ")}</small>
      </span>
      {repair || healthy ? (
        <RowStatus status={repair ? "repair" : "ready"} />
      ) : (
        <span className={css.status}>{t("details")}</span>
      )}
      <ChevronRight />
    </button>
  )
}
