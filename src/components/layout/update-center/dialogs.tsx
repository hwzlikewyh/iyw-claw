import { useState, type ReactNode } from "react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog"
import { useRuntimeEnvironment } from "@/lib/runtime-environment"
import { RuntimeRepairProgress } from "@/components/settings/runtime-environment-status"
import {
  groupFor,
  keyFor,
  marketBlock,
  versionText,
  type Entry,
  type Group,
} from "./model"
import { actionLabel, Glyph, useName } from "./rows"
import css from "./center.module.css"

interface LayerProps {
  title: string
  close: () => void
  children: ReactNode
  actions?: ReactNode
}
export function Layer({ title, close, children, actions }: LayerProps) {
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogContent className="flex max-h-[min(720px,calc(100dvh-2rem))] flex-col gap-4 overflow-hidden rounded-xl p-5 sm:p-6">
        <DialogTitle className="pr-8 text-base font-semibold">
          {title}
        </DialogTitle>
        <DialogDescription className="sr-only">{title}</DialogDescription>
        <div className="min-h-0 space-y-4 overflow-y-auto overscroll-contain pr-1 [overflow-wrap:anywhere] [scrollbar-width:thin]">
          {children}
        </div>
        {actions}
      </DialogContent>
    </Dialog>
  )
}
export function Choices({ children }: { children: ReactNode }) {
  const t = useTranslations("UpdateCenter")
  return (
    <div className="flex shrink-0 flex-wrap justify-end gap-2">
      <DialogClose asChild>
        <Button variant="outline" className="rounded-lg">
          {t("cancel")}
        </Button>
      </DialogClose>
      {children}
    </div>
  )
}
interface ConfirmProps {
  rows: Entry[]
  close: () => void
  submit: (items: Entry[]) => void
  busy: boolean
}
export const groups: Group[] = ["system", "extensions"]
function ReviewNotes({ rows }: { rows: Entry[] }) {
  const t = useTranslations("UpdateCenter")
  const has = (kind: Entry["kind"]) => rows.some((row) => row.kind === kind)
  return (
    <div className="space-y-1 text-[13px] text-muted-foreground">
      {has("plugin") && <p>{t("reviewPlugin")}</p>}
      {has("connector") && <p>{t("reviewConnector")}</p>}
      {has("app") && <p>{t("reviewApp")}</p>}
      {has("agent") && !has("app") && <p>{t("reviewAgent")}</p>}
    </div>
  )
}
function ReviewList({ rows }: { rows: Entry[] }) {
  const name = useName()
  return (
    <>
      {rows.map((row) => (
        <div className={css.review} key={keyFor(row)}>
          <Glyph row={row} />
          <span className="min-w-0 break-words">{name(row)}</span>
          <small>{versionText(row.version)}</small>
        </div>
      ))}
    </>
  )
}
export function Confirm({ rows, close, submit, busy }: ConfirmProps) {
  const t = useTranslations("UpdateCenter")
  const [choice, setChoice] = useState({ system: true, extensions: true })
  const selected = rows.filter((row) => choice[groupFor(row.kind)])
  const both = groups.every((group) =>
    rows.some((row) => groupFor(row.kind) === group)
  )
  return (
    <Layer
      title={t("choose")}
      close={close}
      actions={
        <Choices>
          <Button
            disabled={busy || !selected.length}
            className="rounded-lg"
            onClick={() => submit(selected)}
          >
            {selected.length
              ? t("confirm", { count: selected.length })
              : t("selection")}
          </Button>
        </Choices>
      }
    >
      {groups.map((group) => {
        const items = rows.filter((row) => groupFor(row.kind) === group)
        if (!items.length) return null
        return (
          <section key={group} className="space-y-2">
            <label className="flex items-center gap-2 text-sm font-medium">
              {both && (
                <Checkbox
                  checked={choice[group]}
                  onCheckedChange={(value) =>
                    setChoice({ ...choice, [group]: value === true })
                  }
                />
              )}
              {t(`groups.${group}`)} ({items.length})
            </label>
            <div
              className="rounded-lg bg-muted/60 px-3"
              aria-disabled={!choice[group]}
            >
              <ReviewList rows={items} />
            </div>
          </section>
        )
      })}
      <ReviewNotes rows={selected} />
    </Layer>
  )
}
export function Repair({
  close,
  onDone,
}: {
  close: () => void
  onDone: () => void
}) {
  const t = useTranslations("UpdateCenter")
  const env = useRuntimeEnvironment()
  const start = async () => {
    await env.repair()
    onDone()
  }
  return (
    <Layer
      title={t("repair")}
      close={close}
      actions={
        <Choices>
          <Button
            className="rounded-lg"
            onClick={() => void start()}
            disabled={!!env.busy || env.report?.writerBusy || env.repaired}
          >
            {t("repair")}
          </Button>
        </Choices>
      }
    >
      <p className="text-sm text-muted-foreground">{t("repairBody")}</p>
      {env.busy === "repairing" && (
        <RuntimeRepairProgress progress={env.progress} />
      )}
      {env.error && (
        <p role="alert" className="break-words text-sm text-destructive">
          {env.error}
        </p>
      )}
      {env.repaired && <p role="status">{t("status.ready")}</p>}
    </Layer>
  )
}
function ItemNotice({ row }: { row: Entry }) {
  const t = useTranslations("UpdateCenter")
  const reason = marketBlock(row)
  if (reason)
    return t(`marketBlocked.${reason}`, {
      minimum: versionText(row.note ?? ""),
    })
  if (driverBlocked(row))
    return t("blockedDriver", {
      required: row.note ?? "",
      version: row.version,
    })
  return row.status === "review" ? t("marketReview") : t(`status.${row.status}`)
}
function driverBlocked(row: Entry) {
  return (
    row.status === "incompatible" &&
    row.kind === "component" &&
    row.id === "cua-driver"
  )
}
export function Detail({
  row,
  close,
  action,
  children,
}: {
  row: Entry
  close: () => void
  action?: () => void
  children?: ReactNode
}) {
  const t = useTranslations("UpdateCenter")
  const name = useName()(row)
  const blocked = driverBlocked(row)
  const target = blocked ? row.note : row.version
  return (
    <Layer
      title={name}
      close={close}
      actions={
        action && (
          <Choices>
            <Button className="rounded-lg" onClick={action}>
              {t(actionLabel(row))}
            </Button>
          </Choices>
        )
      }
    >
      <div className="space-y-2 text-sm">
        <p className="flex justify-between gap-3">
          {t("current")}
          <span>{versionText(row.installed)}</span>
        </p>
        {target && row.installed !== target && (
          <p className="flex justify-between gap-3">
            {blocked ? t("driverRequired") : t("target")}
            <span>{versionText(target)}</span>
          </p>
        )}
      </div>
      {row.kind !== "app" && (
        <p className="text-sm text-muted-foreground">
          <ItemNotice row={row} />
        </p>
      )}
      {children}
    </Layer>
  )
}
