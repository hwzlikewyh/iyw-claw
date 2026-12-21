"use client"

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react"
import { useTranslations } from "next-intl"
import { Cloud, CloudOff, RefreshCw, Loader2 } from "lucide-react"
import { Button } from "@/components/ui/button"
import {
  accountMemory,
  type AccountMemoryStatus,
  type CloudRequest,
} from "@/lib/account-memory"
import { toErrorMessage } from "@/lib/app-error"
import { requiresMemoryRestore } from "@/lib/user-memory-reconcile"
import type { UserMemoryEntry } from "@/lib/user-memory-entries"
import { useOptionalIywAccount } from "@/contexts/iyw-account-context"

const RECHECK_MS = 15000
const STARTUP_MS = 1500

function useCloudMemory() {
  const account = useOptionalIywAccount()
  const switching =
    account?.status === "authenticated" &&
    (!!account.actionLoading ||
      !!account.profile?.workspace_pending ||
      account.profile?.logged_in !== true)
  const [status, setStatus] = useState<AccountMemoryStatus>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")
  const seq = useRef(0)
  const invalidate = useCallback(() => {
    seq.current++
    running.current = false
  }, [])
  const running = useRef(false)
  const load = useCallback(async (request: CloudRequest) => {
    if (running.current && request.operation === "status") return
    const id = ++seq.current
    running.current = true
    const action = request.operation !== "status"
    if (action) setBusy(true)
    try {
      let restoreRequired = false
      const next = await accountMemory(request).catch((cause) => {
        if (request.operation === "sync" && requiresMemoryRestore(cause)) {
          restoreRequired = true
          return accountMemory({ operation: "status" })
        }
        throw cause
      })
      if (seq.current !== id || !next) return
      setStatus(next)
      setError("")
      return restoreRequired && !next.locked
    } catch (cause) {
      if (seq.current === id) setError(toErrorMessage(cause))
    } finally {
      if (seq.current === id) {
        running.current = false
        setBusy(false)
      }
    }
  }, [])
  const connecting = status?.state === "connecting"
  useEffect(() => {
    if (switching) return
    const check = () => {
      if (document.visibilityState === "visible")
        void load({ operation: "status" })
    }
    check()
    const timer = window.setInterval(
      check,
      connecting ? STARTUP_MS : RECHECK_MS
    )
    document.addEventListener("visibilitychange", check)
    return () => {
      invalidate()
      clearInterval(timer)
      document.removeEventListener("visibilitychange", check)
    }
  }, [switching, load, connecting, invalidate])
  return { status, error, load, busy, switching }
}

const CloudContext = createContext<ReturnType<typeof useCloudMemory> | null>(
  null
)
export function CloudMemoryProvider({ children }: { children: ReactNode }) {
  const account = useOptionalIywAccount()
  const identity = JSON.stringify([
    account?.status,
    account?.profile?.user_id,
    account?.profile?.org_code,
    account?.profile?.workspace_pending,
  ])
  return <AccountSession key={identity}>{children}</AccountSession>
}
function AccountSession({ children }: { children: ReactNode }) {
  const state = useCloudMemory()
  if (state.switching || (!state.status && !state.error)) return null
  return (
    <CloudContext.Provider value={state}>
      {state.status?.locked ? (
        <div className="mx-auto flex h-full max-w-lg flex-col justify-center p-6">
          <CloudSummary />
        </div>
      ) : (
        children
      )}
    </CloudContext.Provider>
  )
}
export function useCloudVersion() {
  const cloud = useContext(CloudContext)
  return cloud?.status?.version ?? ""
}

export function CloudSummary({
  onRestoreRequired,
}: {
  onRestoreRequired?: () => void
}) {
  const t = useTranslations("UserMemorySettings.cloud")
  const cloud = useContext(CloudContext)
  if (!cloud) return null
  const { status, busy, error, load } = cloud
  const sync = async () => {
    if (await load({ operation: "sync" })) onRestoreRequired?.()
  }
  const state = error ? "offline" : (status?.state ?? "connecting")
  const Icon = state === "offline" || state === "signed_out" ? CloudOff : Cloud
  return (
    <section
      aria-label={t("title")}
      className="flex min-w-0 flex-wrap items-center justify-between gap-2 border-b pb-3"
    >
      <div className="min-w-0 flex-1 space-y-1">
        <div
          role="status"
          className="flex flex-wrap items-center gap-2 text-sm font-medium"
        >
          <Icon className="size-4 text-primary" />
          {t("title")}
          <span className="text-xs font-normal text-muted-foreground">
            {t(status?.locked && state === "signed_out" ? "protected" : state, {
              count: status?.count ?? 0,
            })}
          </span>
          {!status?.locked && status?.lastSync && (
            <time className="text-xs font-normal text-muted-foreground">
              {new Date(status.lastSync).toLocaleString()}
            </time>
          )}
        </div>
        <p className="text-xs leading-5 text-muted-foreground">
          {t(status?.locked ? "locked" : "hint")}
        </p>
        {!status?.locked && status?.excluded ? (
          <p className="text-xs text-muted-foreground">
            {t("excluded", { count: status.excluded })}
          </p>
        ) : null}
        {status?.pending ? (
          <p className="text-xs">{t("pending", { count: status.pending })}</p>
        ) : null}
        {(error || status?.detail) && (
          <p
            role="alert"
            className="text-xs text-destructive [overflow-wrap:anywhere]"
          >
            {error || status?.detail}
          </p>
        )}
      </div>
      {state !== "signed_out" && (
        <Button
          size="sm"
          variant="outline"
          disabled={busy || state === "disabled"}
          onClick={() => void sync()}
        >
          {busy ? (
            <Loader2 className="size-3 animate-spin" />
          ) : (
            <RefreshCw className="size-3" />
          )}
          {t("sync")}
        </Button>
      )}
    </section>
  )
}

export function CloudEntryAction({
  entry,
  disabled,
}: {
  entry: UserMemoryEntry
  disabled: boolean
}) {
  const cloud = useContext(CloudContext)
  const t = useTranslations("UserMemorySettings.cloud")
  if (!entry.cloudKey || !cloud?.status) return null
  const { status, load, busy } = cloud
  const restore = entry.cloudWithdrawn
  const label = restore
    ? t("local")
    : entry.cloudOnly
      ? t("remote")
      : t("synced")
  const action = restore ? t("restore") : t("withdraw")
  const change = () => {
    if (
      !entry.cloudKey ||
      !window.confirm(t(restore ? "restorePrompt" : "withdrawPrompt"))
    )
      return
    void load({
      operation: restore ? "restore" : "withdraw",
      key: entry.cloudKey,
      version: status.version,
    })
  }
  return (
    <span className="inline-flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
      {restore ? (
        <CloudOff className="size-3" />
      ) : (
        <Cloud className="size-3 text-primary" />
      )}
      {label}
      <button
        type="button"
        className="px-1 text-primary hover:underline disabled:opacity-50"
        disabled={disabled || busy || status.state !== "ready"}
        onClick={change}
      >
        {action}
      </button>
    </span>
  )
}
