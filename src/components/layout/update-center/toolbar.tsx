import { Tabs } from "radix-ui"
import {
  ArrowUpCircle,
  ChevronDown,
  Download,
  Loader2,
  RefreshCw,
  Settings2,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { usesTauriUpdater } from "@/lib/updater"
import { Button } from "@/components/ui/button"
import {
  DialogClose,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog"
import type { CenterState } from "./controller"
import { canUpdate, groupFor, keyFor, tabs, type Entry } from "./model"
import type { Popup } from "./center"
import { useName } from "./rows"
import css from "./center.module.css"

export function visibleTabs(rows: Entry[]) {
  return tabs.filter(
    (tab) =>
      tab === "overview" ||
      tab === "history" ||
      groupFor(tab) === "system" ||
      rows.some((row) => row.kind === tab)
  )
}
export function Navigation({ rows }: { rows: Entry[] }) {
  const t = useTranslations("UpdateCenter")
  return (
    <Tabs.List className={css.tabs} aria-label={t("title")}>
      {visibleTabs(rows).map((tab) => {
        const items = rows.filter((row) => row.kind === tab)
        const count = items.filter(canUpdate).length
        const warning = items.some((row) =>
          ["repair", "review", "incompatible"].includes(row.status)
        )
        return (
          <Tabs.Trigger value={tab} key={tab}>
            {t(`tabs.${tab}`)}
            {count > 0 ? <span>{count}</span> : warning ? <i /> : null}
          </Tabs.Trigger>
        )
      })}
    </Tabs.List>
  )
}
export function Header({
  count,
  checking,
  check,
  disabled,
}: {
  count: number
  checking: boolean
  check: () => void
  disabled: boolean
}) {
  const t = useTranslations("UpdateCenter")
  const Icon = checking ? Loader2 : RefreshCw
  return (
    <div className={css.header}>
      <DialogTitle>
        <ArrowUpCircle aria-hidden className="size-5" />
        {t("title")}
      </DialogTitle>
      {count > 0 && <span className={css.pill}>{t("count", { count })}</span>}
      <DialogDescription className="sr-only">{t("check")}</DialogDescription>
      <Button
        variant="ghost"
        size="sm"
        className="ml-auto rounded-lg"
        aria-label={t("check")}
        onClick={check}
        disabled={disabled || checking}
      >
        <Icon className={checking ? "animate-spin" : ""} />
        <span>{t("check")}</span>
      </Button>
    </div>
  )
}
type FooterProps = {
  center: CenterState
  rows: Entry[]
  busy: boolean
  onPopup: (popup: Popup) => void
}
function Progress({ center, rows }: FooterProps) {
  const t = useTranslations("UpdateCenter")
  const name = useName()
  const progress = rows.find(
    (row) => keyFor(row) === center.active && row.kind !== "app"
  )
  return progress ? (
    <span
      role="status"
      className="hidden min-w-0 truncate text-xs text-muted-foreground sm:block"
    >
      {t("updating", {
        name: name(progress),
      })}
    </span>
  ) : null
}
export function Footer(props: FooterProps) {
  const { center, rows, busy, onPopup } = props
  const t = useTranslations("UpdateCenter")
  const prefs = center.preferences
  const extensions = useBrandVisibility()("skills")
  const system = usesTauriUpdater() && center.device?.appUpdate !== false
  const mode = !system
    ? prefs?.extensions
    : !extensions || prefs?.extensions === prefs?.system
      ? prefs?.system
      : undefined
  const actions = rows.filter(canUpdate)
  return (
    <div className={css.footer}>
      {(system || extensions) && (
        <Button
          variant="ghost"
          size="sm"
          className={css.preference}
          disabled={!prefs || !!center.active || center.checking}
          onClick={() => onPopup({ view: "settings" })}
        >
          <Settings2 />
          {mode ? t(`mode.${mode}`) : t("settings")}
          <ChevronDown className="size-3" />
        </Button>
      )}
      <Progress {...props} />
      {actions.length > 0 && !center.active && (
        <DialogClose asChild>
          <Button variant="ghost" size="sm" className={css.later}>
            {t("later")}
          </Button>
        </DialogClose>
      )}
      {actions.length && !center.active ? (
        <Button
          disabled={busy}
          onClick={() => onPopup({ view: "confirm", rows: actions })}
        >
          <Download />
          {t("all", { count: actions.length })}
        </Button>
      ) : (
        <DialogClose asChild>
          <Button>{t(center.active ? "background" : "done")}</Button>
        </DialogClose>
      )}
    </div>
  )
}
