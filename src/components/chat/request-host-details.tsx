import { useFormatter, useTranslations } from "next-intl"
import type { RequestHostSample } from "@/lib/request-host-diagnostics"

type T = ReturnType<typeof useHostTranslations>
const useHostTranslations = () =>
  useTranslations("Folder.chat.acpConnections.modelNetwork.host")
const GIB = 1024 ** 3

export function RequestHostDetails({
  sample,
}: {
  sample: RequestHostSample | null
}) {
  const t = useHostTranslations()
  const fmt = useFormatter()
  if (!sample) return <p>{t("unavailable")}</p>
  const { resources, disk, gateway } = sample
  return (
    <>
      <p className="font-medium">
        {t("sample", {
          time: fmt.dateTime(new Date(sample.sampledAt), {
            hour: "2-digit",
            minute: "2-digit",
            second: "2-digit",
          }),
        })}
      </p>
      <p>
        {t("gateway")} {gateway.origin} · {gatewayLine(gateway, t)}
      </p>
      {gateway.dnsMs != null && (
        <p>
          {t("dns", { time: gateway.dnsMs })}
          {gateway.tcpMs != null && <> · {t("tcp", { time: gateway.tcpMs })}</>}
        </p>
      )}
      <ResourceDetails resources={resources} />
      <DiskDetails disk={disk} />
    </>
  )
}

function ResourceDetails({
  resources,
}: {
  resources: RequestHostSample["resources"]
}) {
  const t = useHostTranslations()
  const fmt = useFormatter()
  const number = (n: number) => fmt.number(n, { maximumFractionDigits: 2 })
  return (
    <>
      <p>
        {resources.cpuPercent == null
          ? t("cpuUnknown")
          : t("cpu", {
              percent: number(resources.cpuPercent),
              time: resources.cpuSampleMs ?? 0,
            })}
      </p>
      <p>
        {resources.totalBytes && resources.availableBytes != null
          ? t("ram", {
              free: number(resources.availableBytes / GIB),
              total: number(resources.totalBytes / GIB),
              state: t(`memory.${resources.pressure ?? "unknown"}`),
            })
          : t("ramUnknown")}
      </p>
    </>
  )
}

function DiskDetails({ disk }: { disk: RequestHostSample["disk"] }) {
  const t = useHostTranslations()
  const fmt = useFormatter()
  const number = (n: number) => fmt.number(n, { maximumFractionDigits: 2 })
  return (
    <>
      <p>
        {disk.availableBytes != null && disk.totalBytes != null
          ? t("space", {
              free: number(disk.availableBytes / GIB),
              total: number(disk.totalBytes / GIB),
            })
          : t("spaceUnknown")}
      </p>
      <p>
        {disk.io?.failure && disk.io.stage
          ? t("diskError", {
              stage: t(`stage.${disk.io.stage}`),
              reason: t(`io.${disk.io.failure}`),
            })
          : disk.io?.writeMs != null && disk.io.readMs != null
            ? t("diskOk", {
                bytes: disk.probeBytes ?? 0,
                write: number(disk.io.writeMs),
                read: number(disk.io.readMs),
              })
            : t(`sampleFailure.${disk.failure ?? "unavailable"}`)}
        {disk.io?.osCode != null && (
          <> · {t("osCode", { code: disk.io.osCode })}</>
        )}
      </p>
    </>
  )
}

function gatewayLine(gateway: RequestHostSample["gateway"], t: T) {
  if (gateway.failure) {
    const cause = t(`network.${gateway.failure}`)
    return gateway.osCode == null
      ? cause
      : `${cause} · ${t("osCode", { code: gateway.osCode })}`
  }
  return t("http", { code: gateway.httpStatus ?? 0, time: gateway.httpMs ?? 0 })
}
