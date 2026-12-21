"use client"

import { useEffect, useMemo, useState, type ReactNode } from "react"
import { AlertTriangle, Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"

import { NetworkDiagnosisDetails } from "./model-network-details"
import { useConnection } from "@/hooks/use-connection"
import { useSessionActivity } from "@/hooks/use-session-activity"
import { useVisibleNow } from "@/hooks/use-visible-now"
import type { ObservedSessionActivity } from "@/lib/session-activity"
import {
  hostFinding,
  reportedRequestCause,
} from "@/lib/request-host-diagnostics"
import { classifyAgentRuntimeError } from "@/lib/agent-runtime-error"
import {
  clearModelNetworkDiagnosis,
  getModelNetworkDiagnosis,
  type ModelNetworkDiagnosis,
} from "@/lib/model-network-diagnostics"
import { cn } from "@/lib/utils"

const MILLISECONDS_PER_SECOND = 1_000
const SEVERE_RETRY_ATTEMPTS = 2
const NETWORK_ERROR_KINDS = new Set([
  "networkError",
  "requestTimeout",
  "serviceUnavailable",
  "modelOverloaded",
  "modelStreamInterrupted",
])
const NETWORK_ERROR_KEYS = [
  "backendErrors.networkError",
  "backendErrors.requestTimeout",
  "backendErrors.serviceUnavailable",
  "backendErrors.modelStreamInterrupted",
] as const
const NETWORK_RETRY_REASONS = new Set([
  "windowsLoopbackConnectTimeout",
  "networkError",
  "serverError",
  "streamDisconnected",
])
const NON_NETWORK_FAILURE_RE =
  /insufficient_points|insufficient[ _-]+(?:balance|quota|credit|funds)|(?:balance|quota|credit)[ _-]+(?:insufficient|exhausted)|credit balance (?:is )?too low|payment[ _-]+required|billing|余额不足|额度不足|配额不足|欠费/i

function isModelNetworkError(
  error: string | null,
  messages: string[]
): boolean {
  if (!error) return false
  if (
    /max_output_tokens|max_tokens|context_length_exceeded/i.test(error) ||
    NON_NETWORK_FAILURE_RE.test(error)
  ) {
    return false
  }
  const kind =
    classifyAgentRuntimeError(error) ??
    classifyAgentRuntimeError(`API Error: ${error}`)
  if (kind && kind !== "requestFailed") return NETWORK_ERROR_KINDS.has(kind)
  return (
    messages.some((message) => error.startsWith(message)) ||
    /^(?:Internal error:\s*["']?)?stream disconnected before completion:/i.test(
      error
    )
  )
}

export function ModelNetworkStatus({
  contextKey,
  recordedFailure,
  recordedCategory,
}: {
  contextKey: string
  recordedFailure?: string
  recordedCategory?: string
}) {
  const t = useTranslations("Folder.chat.acpConnections")
  const { error, loadError, status } = useConnection(contextKey)
  const activity = useSessionActivity(contextKey)
  const retry = activity?.snapshot
  const retrying = status === "prompting" && Boolean(retry?.retrying_since)
  const attempt = retry?.retry_attempt
  const retryReason = retry?.retry_reason
  const runtimeErrorKind = classifyAgentRuntimeError(
    recordedFailure ?? (retrying ? retryReason : error) ?? error ?? ""
  )
  const pointsUnavailable = runtimeErrorKind === "pointsBalanceUnavailable"
  const authorizationError =
    pointsUnavailable ||
    runtimeErrorKind === "insufficientBalance" ||
    runtimeErrorKind === "quotaExceeded" ||
    runtimeErrorKind === "imageAccessDenied"
  const reported = reportedRequestCause(recordedFailure ?? error)
  const networkError =
    !loadError &&
    runtimeErrorKind !== "sessionBindingUnavailable" &&
    runtimeErrorKind !== "imageResourceUnavailable" &&
    runtimeErrorKind !== "upstreamStreamTimeout" &&
    !authorizationError &&
    (Boolean(reported) ||
      recordedCategory === "connection" ||
      isModelNetworkError(
        recordedFailure ?? error,
        NETWORK_ERROR_KEYS.map((key) => t(key))
      ))
  const gatewayRetry =
    !recordedFailure &&
    retrying &&
    activity &&
    retry?.retry_at &&
    attempt &&
    retry.retry_max_attempts
      ? {
          activity,
          retryAt: retry.retry_at,
          progress: { attempt, max: retry.retry_max_attempts },
        }
      : null
  const networkIssue =
    !pointsUnavailable &&
    (networkError ||
      Boolean(gatewayRetry && retryReason !== "emptyStreamTimeout") ||
      (!recordedFailure &&
        retrying &&
        (!retryReason || NETWORK_RETRY_REASONS.has(retryReason))))
  const diagnosisScope = useMemo(
    () => ({ contextKey, networkIssue }),
    [contextKey, networkIssue]
  )

  const [diagnosisState, setDiagnosisState] = useState<{
    scope: typeof diagnosisScope | null
    diagnosis: ModelNetworkDiagnosis | null
  }>({ scope: null, diagnosis: null })

  useEffect(() => {
    let cancelled = false
    if (!networkIssue) {
      clearModelNetworkDiagnosis(contextKey)
      return
    }

    getModelNetworkDiagnosis(contextKey)
      .then((diagnosis) => {
        if (!cancelled) setDiagnosisState({ scope: diagnosisScope, diagnosis })
      })
      .catch(() => {
        if (!cancelled)
          setDiagnosisState({ scope: diagnosisScope, diagnosis: null })
      })
    return () => {
      cancelled = true
    }
  }, [contextKey, diagnosisScope, networkIssue, attempt])

  if ((recordedFailure || !retrying) && !networkError) return null

  const severe = (attempt ?? 0) >= SEVERE_RETRY_ATTEMPTS
  const message = networkError
    ? t("modelNetwork.disconnected")
    : t("modelNetwork.retrying")

  return (
    <ModelNetworkBanner
      message={
        retrying &&
        !recordedFailure &&
        retryReason === "windowsLoopbackConnectTimeout" ? (
          t("modelNetwork.windowsLoopbackConnectTimeout")
        ) : reported && !recordedFailure ? (
          t(`modelNetwork.host.reported.${reported}`)
        ) : gatewayRetry ? (
          <GatewayRetryMessage {...gatewayRetry} />
        ) : recordedFailure ? (
          t("modelNetwork.host.recorded")
        ) : (
          message
        )
      }
      networkError={networkError && !gatewayRetry}
      severe={severe}
      attempts={
        gatewayRetry && retryReason === "emptyStreamTimeout"
          ? t("modelNetwork.emptyStreamTimeout")
          : gatewayRetry && retryReason
            ? retryReason.replace(" · points_balance_unavailable", "")
            : retrying && !networkError && attempt != null && attempt > 0
              ? t("modelNetwork.attempts", { count: attempt })
              : null
      }
      diagnosis={
        networkIssue && diagnosisState.scope === diagnosisScope
          ? diagnosisState.diagnosis
          : null
      }
      gatewayStatus={gatewayRetry ? retryReason?.split(" · ", 1)[0] : null}
      pointsUnavailable={pointsUnavailable}
      diagnosisLoading={networkIssue && diagnosisState.scope !== diagnosisScope}
    />
  )
}

function GatewayRetryMessage({
  activity,
  retryAt,
  progress,
}: {
  activity: ObservedSessionActivity
  retryAt: string
  progress: { attempt: number; max: number }
}) {
  const t = useTranslations("Folder.chat.acpConnections.modelNetwork")
  const now = useVisibleNow(true)
  const elapsed = Math.max(0, now - activity.receivedAt)
  const remaining =
    Date.parse(retryAt) - Date.parse(activity.snapshot.sampled_at) - elapsed
  const seconds = Math.ceil(remaining / MILLISECONDS_PER_SECOND)
  if (seconds <= 0) return t("reconnectNow", progress)
  return (
    <>
      {t("reconnectWait", progress)}
      <span role="timer" aria-live="off" className="ms-2">
        {t("retryIn", { seconds })}
      </span>
    </>
  )
}

function ModelNetworkBanner({
  message,
  networkError,
  severe,
  attempts,
  diagnosis,
  diagnosisLoading,
  gatewayStatus,
  pointsUnavailable,
}: {
  message: ReactNode
  networkError: boolean
  severe: boolean
  attempts: string | null
  diagnosis: ModelNetworkDiagnosis | null
  diagnosisLoading: boolean
  gatewayStatus?: string | null
  pointsUnavailable: boolean
}) {
  const t = useTranslations("Folder.chat.acpConnections.modelNetwork")
  const gateway =
    gatewayStatus === "HTTP 504"
      ? "gateway.timeout"
      : gatewayStatus === "HTTP 503"
        ? "gateway.unavailable"
        : gatewayStatus === "HTTP 502"
          ? "gateway.badResponse"
          : null
  const Icon = networkError || severe ? AlertTriangle : Loader2
  const finding = diagnosis?.host && hostFinding(diagnosis.host)
  return (
    <div
      role={networkError || severe ? "alert" : "status"}
      aria-live="polite"
      className={cn(
        "mb-2 shrink-0 rounded-md border px-3 py-2 text-xs",
        networkError
          ? "border-destructive/20 bg-destructive/5 text-destructive"
          : "border-amber-500/30 bg-amber-500/10 text-amber-700 dark:text-amber-300"
      )}
    >
      <div className="flex items-start gap-2">
        <Icon
          aria-hidden="true"
          className={cn(
            "mt-0.5 size-4 shrink-0",
            !networkError && !severe && "animate-spin"
          )}
        />
        <p className="min-w-0 break-words leading-relaxed">
          {message}
          {attempts && <span className="ms-2 opacity-80">{attempts}</span>}
        </p>
      </div>
      {pointsUnavailable ? (
        <p className="mt-2 leading-relaxed">{t("checkingPoints")}</p>
      ) : gateway ? (
        <p className="mt-2 leading-relaxed">{t(gateway)}</p>
      ) : null}
      {finding && (
        <p className="mt-2 leading-relaxed">
          {t("host.observed", { finding: t(`host.${finding}`) })}
        </p>
      )}
      {diagnosisLoading ? <p className="mt-2">{t("checking")}</p> : null}
      {diagnosis ? <NetworkDiagnosisDetails diagnosis={diagnosis} /> : null}
    </div>
  )
}
