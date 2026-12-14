"use client"

import { useEffect } from "react"
import { useRouter } from "next/navigation"
import { isDesktop } from "@/lib/platform"
import { getIywClawToken, getIywClawWebBaseUrl } from "@/lib/transport/web-auth"
import {
  consumeInstallerRestoredRoute,
  consumeRestoredRoute,
} from "@/lib/update-restore"

function consumeDesktopRestoreRoute(): string | null {
  const source = new URLSearchParams(window.location.search).get("restore")
  if (source !== "installer") return consumeRestoredRoute()
  const installerRoute = consumeInstallerRestoredRoute()
  const relaunchRoute = consumeRestoredRoute()
  return installerRoute ?? relaunchRoute
}

export default function Page() {
  const router = useRouter()
  useEffect(() => {
    if (isDesktop()) {
      // After a self-relaunch (update install, storage migration) drop the
      // user back on the screen they had open instead of the default.
      router.replace(consumeDesktopRestoreRoute() ?? "/workspace")
      return
    }
    // Web mode: validate token before entering app
    const token = getIywClawToken()
    if (!token) {
      router.replace("/login")
      return
    }
    // Verify token is still valid
    fetch(`${getIywClawWebBaseUrl()}/api/health`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: "{}",
    })
      .then((res) => {
        if (res.ok) {
          router.replace("/workspace")
          return
        }
        if (res.status === 401) {
          // Token genuinely rejected → clear it and re-authenticate.
          localStorage.removeItem("iyw-claw_token")
          router.replace("/login")
          return
        }
        // Server reachable but unhealthy (5xx / proxy error). Keep the token
        // and enter the app; the in-app reconnect dialog handles recovery
        // instead of bouncing a valid session to /login.
        router.replace("/workspace")
      })
      .catch(() => {
        // Server unreachable (restart, network blip, sleep/wake). The token is
        // almost certainly still valid — don't discard it. Enter the workspace
        // and let WebConnectionGuard surface the offline state and recover.
        router.replace("/workspace")
      })
  }, [router])
  return null
}
