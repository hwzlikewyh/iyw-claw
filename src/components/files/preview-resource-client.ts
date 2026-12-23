import {
  getTransport,
  getShellTransport,
  getServerBaseUrl,
  getActiveRemoteConnectionId,
} from "@/lib/transport"

export interface PreviewResource {
  id: string
  url: string
  size: number
}
export interface ResourceState {
  key: string
  resource?: PreviewResource
  error?: string
}
const RENEW_INTERVAL_MS = 30_000

/// 工作区文件随当前连接（本机或远程工作区）打开；外部存储地址（如知识库文件）
/// 始终由当前壳层（桌面本机或网页所连服务端）转发，与远程工作区连接无关。
export type ResourceSource =
  | { rootPath: string; path: string }
  | { url: string }

export function acquireResource(
  options: ResourceSource & { key: string },
  update: (state: ResourceState) => void
) {
  const external = "url" in options
  const connectionId = external ? null : getActiveRemoteConnectionId()
  const transport =
    external || connectionId !== null ? getShellTransport() : getTransport()
  const command = (verb: string) =>
    `${verb}_${connectionId === null ? "" : "remote_"}preview_resource`
  const base = getServerBaseUrl()
  const state = {
    disposed: false,
    resource: undefined as PreviewResource | undefined,
    stopRenew: () => {},
  }
  const release = (resource: PreviewResource) => {
    void transport.call(command("close"), { id: resource.id }).catch(() => {
      console.warn(
        "[preview] release failed; lease expiry will reclaim resource"
      )
    })
  }
  void transport
    .call<PreviewResource>(
      external ? "open_url_preview_resource" : command("open"),
      openArgs(options, connectionId)
    )
    .then((value) => {
      if (state.disposed) {
        release(value)
        return
      }
      state.resource = {
        ...value,
        url: value.url.startsWith("/") ? `${base}${value.url}` : value.url,
      }
      update({ key: options.key, resource: state.resource })
      state.stopRenew = renewResource(
        () => transport.call(command("renew"), { id: value.id }),
        () => {
          if (state.disposed) return
          release(value)
          update({ key: options.key, error: "Preview connection expired" })
        }
      )
    })
    .catch((error: unknown) => {
      if (!state.disposed)
        update({
          key: options.key,
          error:
            error instanceof Error ? error.message : "Unable to open preview",
        })
    })
  return () => {
    state.disposed = true
    state.stopRenew()
    if (state.resource) release(state.resource)
    state.resource = undefined
  }
}

function openArgs(source: ResourceSource, connectionId: number | null) {
  if ("url" in source) return { url: source.url }
  return {
    rootPath: source.rootPath,
    path: source.path,
    ...(connectionId === null ? {} : { connectionId }),
  }
}

function renewResource(renew: () => Promise<unknown>, onError: () => void) {
  let inFlight = false
  const timer = setInterval(() => {
    if (inFlight) return
    inFlight = true
    void renew()
      .catch(() => {
        clearInterval(timer)
        onError()
      })
      .finally(() => {
        inFlight = false
      })
  }, RENEW_INTERVAL_MS)
  return () => clearInterval(timer)
}
