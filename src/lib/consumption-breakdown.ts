import type { ConfirmedConsumption, ConsumptionStage } from "./types"
import { mergeConfirmedPoints, uniqueConsumptionStages } from "./point-decimal"

function purposeOf(row: ConsumptionStage): string {
  if (row.purpose) return row.purpose
  if (row.stage_key === "tool") return "tool"
  if (row.stage_key.startsWith("vision_")) return "image_analysis"
  return "generation"
}

export function consumptionBreakdown(
  consumption?: ConfirmedConsumption | null
) {
  const rows = new Map<
    string,
    {
      key: string
      purpose: string
      name: string | null
      consumption: ConfirmedConsumption
    }
  >()
  for (const record of uniqueConsumptionStages(consumption?.records ?? [])) {
    const purpose = purposeOf(record)
    const name = record.display_name?.trim() || null
    const key = JSON.stringify([purpose, name])
    const value: ConfirmedConsumption = {
      amount: record.actual_points,
      state: record.actual_points == null ? "pending" : "confirmed",
      records: [record],
    }
    rows.set(key, {
      key,
      purpose,
      name,
      consumption: mergeConfirmedPoints(rows.get(key)?.consumption, value)!,
    })
  }
  return [...rows.values()]
}
