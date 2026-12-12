import { ChevronDown } from "lucide-react"
import { useTranslations } from "next-intl"
import { RequestHostDetails } from "./request-host-details"

import type {
  ModelNetworkDiagnosis,
  NetworkProbeStatus,
  WindowsNetworkSnapshot,
} from "@/lib/model-network-diagnostics"

export function NetworkDiagnosisDetails({
  diagnosis,
}: {
  diagnosis: ModelNetworkDiagnosis
}) {
  const t = useTranslations("Folder.chat.acpConnections.modelNetwork")
  return (
    <details className="mt-2 border-t border-current/15 pt-2">
      <summary className="flex cursor-pointer list-none items-center gap-1 font-medium">
        <ChevronDown aria-hidden="true" className="size-3.5" />
        {t("details")}
      </summary>
      <div className="mt-2 space-y-1 ps-5 leading-relaxed">
        <RequestHostDetails sample={diagnosis.host} />
        <ProbeDetail status={diagnosis.client} />
        {diagnosis.appServer && <ProbeDetail status={diagnosis.appServer} />}
        {diagnosis.server && <ProbeDetail status={diagnosis.server} />}
        {diagnosis.applicationProxy && (
          <p>
            {t("applicationProxy")} · {t(`proxy.${diagnosis.applicationProxy}`)}
          </p>
        )}
        {diagnosis.windows && <WindowsDetails snapshot={diagnosis.windows} />}
      </div>
    </details>
  )
}

function WindowsDetails({ snapshot }: { snapshot: WindowsNetworkSnapshot }) {
  const t = useTranslations("Folder.chat.acpConnections.modelNetwork")
  const state = (flag: boolean | null | undefined) =>
    flag == null
      ? t("windows.unreadable")
      : t(flag ? "windows.on" : "windows.off")
  return (
    <>
      <p>{t("windows.manual", { state: state(snapshot.manual) })}</p>
      <p>{t("windows.pac", { state: state(snapshot.pac) })}</p>
      {snapshot.localProxy && snapshot.listening != null && (
        <p>
          {t(snapshot.listening ? "windows.listening" : "windows.unreachable", {
            address: snapshot.localProxy,
          })}
        </p>
      )}
      <p>
        {snapshot.tunnels == null
          ? t("windows.tunnelReadFailed")
          : t("windows.tunnels", { count: snapshot.tunnels })}
      </p>
    </>
  )
}

function ProbeDetail({ status }: { status: NetworkProbeStatus }) {
  const t = useTranslations("Folder.chat.acpConnections.modelNetwork")
  return (
    <p>
      <span className="font-medium">{t(`target.${status.target}`)}</span>
      {status.endpoint && <> ({status.endpoint})</>} ·{" "}
      {t(`status.${status.status}`)}
      {status.elapsedMs !== undefined && (
        <> ({t("latency", { value: status.elapsedMs })})</>
      )}
      {status.failure && <> · {t(`failure.${status.failure}`)}</>}
    </p>
  )
}
