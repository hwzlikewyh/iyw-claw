"use client"

import { useTranslations } from "next-intl"
import { PluginIcon } from "@/components/layout/plugin-icon"
import type { Automation } from "@/lib/types"
import { ScheduleLabel } from "./schedule-label"

const socialPlugin = /^iyw-social-leads(?:-org-[a-f0-9]{16})?$/
const hourlyPattern = /^0 \*\/(1|2|3|4|6|8|12) \* \* \*$/
const slotPattern = /^(\d{1,2}) (\d{1,2}) \* \* (\*|1-5|1)$/

export function collectionBinding(task: Automation) {
  const config = task.config
  if (!config || !("social_collection" in config)) return null
  const value = config.social_collection
  if (!value || typeof value !== "object" || !("slug" in value)) return null
  const { slug } = value
  if (typeof slug !== "string" || !socialPlugin.test(slug)) return null
  const slots =
    "slots" in value && Array.isArray(value.slots) ? value.slots : []
  return {
    slug,
    slots: slots.filter((s): s is string => typeof s === "string"),
  }
}

export function CollectionIcon({ slug, size }: { slug: string; size: string }) {
  const t = useTranslations("Automations")
  return <PluginIcon slug={slug} label={t("collectionApp")} className={size} />
}

function timeSlots(crons: string[]) {
  const day = slotPattern.exec(crons[0])?.[3]
  if (!day) return null
  const times: string[] = []
  for (const cron of crons) {
    const match = slotPattern.exec(cron)
    if (!match || match[3] !== day) return null
    const [, minutes, hours] = match
    times.push(hours.padStart(2, "0") + ":" + minutes.padStart(2, "0"))
  }
  return { day, times }
}

function CollectionTimes({
  crons,
  compact,
}: {
  crons: string[]
  compact: boolean
}) {
  const t = useTranslations("Automations")
  const group = timeSlots(crons)
  if (!group) return <>{t("schedLegacy")}</>
  const { day, times } = group
  const label = (time: string) => {
    if (day === "1") return t("schedWeekly", { day: t("dow1"), time })
    return t(day === "*" ? "schedDaily" : "schedWeekdays", { time })
  }
  const full = label(times.join(t("daySeparator")))
  const summary = label(times[0]) + " +" + (times.length - 1)
  return (
    <span
      className="min-w-0 break-words tabular-nums"
      title={full}
      aria-label={full}
    >
      {compact ? summary : full}
    </span>
  )
}

export function TaskSchedule({
  task,
  compact = false,
}: {
  task: Automation
  compact?: boolean
}) {
  const t = useTranslations("Automations")
  if (!task.cron) return <>{t("manual")}</>
  const collection = collectionBinding(task)
  if (collection?.slots.length) {
    return (
      <CollectionTimes
        crons={[task.cron, ...collection.slots]}
        compact={compact}
      />
    )
  }
  const hours = collection && hourlyPattern.exec(task.cron)?.[1]
  if (hours) return <>{t("collectionHours", { n: Number(hours) })}</>
  return <ScheduleLabel cron={task.cron} emphasizeTime={compact} />
}
