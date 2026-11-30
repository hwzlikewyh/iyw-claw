export type GatewayFailure =
  | "configuration"
  | "dns"
  | "dnsTimeout"
  | "tcp"
  | "tcpTimeout"
  | "tls"
  | "http"
  | "httpTimeout"
type SampleFailure = "busy" | "unavailable" | "timeout"
type DiskFailure = "full" | "denied" | "readonly" | "quota" | "io"

export interface RequestHostSample {
  sampledAt: string
  resources: {
    failure?: SampleFailure
    cpuPercent?: number | null
    cpuSampleMs?: number
    totalBytes?: number
    availableBytes?: number
    pressure?: "comfortable" | "shrinking" | "emergency" | "unknown"
  }
  disk: {
    failure?: SampleFailure
    availableBytes?: number | null
    totalBytes?: number | null
    probeBytes?: number
    io?: {
      writeMs: number | null
      readMs: number | null
      stage: "create" | "write" | "sync" | "read" | "verify" | null
      failure: DiskFailure | null
      osCode: number | null
    }
  }
  gateway: {
    origin?: string
    failure?: GatewayFailure
    dnsMs?: number
    tcpMs?: number
    httpMs?: number
    httpStatus?: number
    osCode?: number | null
  }
}

// 仅匹配明确的错误码或系统报错。普通的 HTTP 502 也可能来自中间网关。
const reportedCauses = [
  [
    "full",
    /\blocal_gateway_disk_full\b|Local request storage is full|\bENOSPC\b|no space left on device/i,
  ],
  [
    "quota",
    /\blocal_gateway_disk_quota\b|Local request storage quota exceeded|\bEDQUOT\b/i,
  ],
  [
    "denied",
    /\blocal_gateway_disk_denied\b|Local request storage access denied/i,
  ],
  [
    "readonly",
    /\blocal_gateway_disk_readonly\b|Local request storage is read-only|\bEROFS\b/i,
  ],
  [
    "memory",
    /\blocal_gateway_memory\b|Local request memory allocation failed|\bENOMEM\b|out of memory|cannot allocate memory/i,
  ],
  [
    "storage",
    /\blocal_gateway_io\b|Local request storage could not be accessed/i,
  ],
  ["budget", /Local request storage budget exhausted/i],
  [
    "dns",
    /\bcloud_gateway_dns\b|Cloud model gateway address could not be resolved|\bENOTFOUND\b|\bEAI_AGAIN\b/i,
  ],
  [
    "tls",
    /\bcloud_gateway_tls\b|Cloud model gateway TLS connection failed|certificate verify failed/i,
  ],
  [
    "connect",
    /\bcloud_gateway_connect\b|Cloud model gateway connection failed|\bECONNREFUSED\b/i,
  ],
  [
    "timeout",
    /\bcloud_gateway_timeout\b|Cloud model (?:response headers|gateway request) timed out/i,
  ],
] as const

export function reportedRequestCause(error?: string | null) {
  return error
    ? reportedCauses.find(([, pattern]) => pattern.test(error))?.[0]
    : undefined
}

const HIGH_CPU_PERCENT = 90
const LOW_TEMP_SPACE_BYTES = 256 * 1024 * 1024
const SLOW_DISK_PROBE_MS = 1_000

export function hostFinding(sample: RequestHostSample) {
  if (sample.gateway.failure)
    return `network.${sample.gateway.failure}` as const
  if (sample.disk.io?.failure) return `io.${sample.disk.io.failure}` as const
  if (sample.disk.failure === "timeout") return "sampleFailure.timeout" as const
  if (
    sample.disk.availableBytes != null &&
    sample.disk.availableBytes < LOW_TEMP_SPACE_BYTES
  )
    return "lowSpace" as const
  if (
    Math.max(sample.disk.io?.writeMs ?? 0, sample.disk.io?.readMs ?? 0) >=
    SLOW_DISK_PROBE_MS
  )
    return "slowDisk" as const
  if (
    sample.resources.pressure === "emergency" ||
    sample.resources.pressure === "shrinking"
  )
    return `memory.${sample.resources.pressure}` as const
  if ((sample.resources.cpuPercent ?? 0) >= HIGH_CPU_PERCENT)
    return "highCpu" as const
  return null
}
