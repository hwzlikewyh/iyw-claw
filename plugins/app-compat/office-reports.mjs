import { officeTeardown, replaceOnce } from "./patches.mjs"

// 关闭时先拒收延迟的选区上报，再等进行中的上报结束，最后释放视图。
function trackOfficeReports(host) {
  let closing = false
  const pending = new Set()
  host.reportView = (report) => {
    if (closing) return
    const task = report()
    pending.add(task)
    task.finally(() => pending.delete(task))
  }
  host.app.onteardown = async () => {
    closing = true
    try {
      await Promise.all(pending)
      const result = await host.app.callServerTool({
        name: "release_view",
        arguments: { viewId: host.viewId },
      })
      if (result.isError) throw Error("Could not release the document preview")
      return {}
    } catch (error) {
      closing = false
      throw error
    }
  }
}

export function guardOfficePanel(html) {
  return replaceOnce(
    html,
    officeTeardown,
    `(${trackOfficeReports.toString()})(window.__officeHost);`
  )
}

export function guardOfficeReports(source) {
  const report =
    /setTimeout\(\(\)=>\{([\w$]+\("report_view",\{viewId:([\w$]+)\.viewId,path:[\w$]+\.info\.path,at:[\w$]+,selection:[\w$]+\}\)\.catch\(\(\)=>\{\}\))\},400\)/g
  const calls = [...source.matchAll(report)]
  if (calls.length !== 1) throw Error("Upstream view report changed")
  const [, send, host] = calls[0]
  return replaceOnce(source, send, `${host}.reportView(()=>${send})`)
}
