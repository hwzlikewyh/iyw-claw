import { AsyncLocalStorage } from "node:async_hooks"

const MAX_EDITOR_CONVERSATIONS = 8

function trustedScope(meta, conversations) {
  const id = meta?.["iyw/conversationId"]
  const draft = meta?.["iyw/draftId"]
  if (
    id !== undefined &&
    (typeof id !== "string" || !/^[1-9][0-9]{0,9}$/.test(id))
  )
    throw Error("Invalid conversation")
  if (
    draft !== undefined &&
    (typeof draft !== "string" || !/^-[1-9][0-9]{0,9}$/.test(draft))
  )
    throw Error("Invalid draft")
  const key = id || draft
  if (!key)
    throw Error("Trusted original-assistant conversation context is required")
  if (!conversations.has(key) && id && conversations.has(draft)) {
    conversations.set(id, conversations.get(draft))
    conversations.delete(draft)
  }
  if (!conversations.has(key)) {
    if (conversations.size >= MAX_EDITOR_CONVERSATIONS)
      throw Error("Too many editor conversations; close unused editor pages")
    conversations.set(key, {})
  }
  return { id: key, state: conversations.get(key) }
}

export function installConversationScope(server) {
  const current = new AsyncLocalStorage(),
    conversations = new Map()
  const register = server.registerTool.bind(server)
  let beforeTool
  server.registerTool = (name, config, callback) =>
    register(name, config, (args, extra) => {
      const entry = trustedScope(extra?._meta, conversations)
      return current.run(entry, async () => {
        if (beforeTool) await beforeTool(entry)
        const result = await callback(args, extra)
        if (name === "_editor_detach" && !result.isError)
          conversations.delete(entry.id)
        return result
      })
    })
  const proxy = (key, create) =>
    new Proxy(
      {},
      {
        get(_target, property) {
          if (property === "then") return undefined
          const state = current.getStore()?.state
          if (!state) throw Error("Editor conversation context is unavailable")
          const object = (state[key] ??= create())
          const value = Reflect.get(object, property, object)
          return typeof value === "function" ? value.bind(object) : value
        },
      }
    )
  return {
    proxy,
    current: () => current.getStore(),
    onBind: (fn) => {
      beforeTool = fn
    },
  }
}
