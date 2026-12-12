import { getTransport } from "@/lib/transport"
import type { AppUpdateChannel } from "@/lib/updater"

export interface AppReleaseHistoryItem {
  version: string
  title: string
  notes: string
  publishedAt?: string | null
  channel: AppUpdateChannel
}

export interface AppReleaseHistory {
  items: AppReleaseHistoryItem[]
}

export function getAppReleaseHistory(
  channel: AppUpdateChannel
): Promise<AppReleaseHistory> {
  return getTransport().call<AppReleaseHistory>("get_app_release_history", {
    channel,
  })
}
