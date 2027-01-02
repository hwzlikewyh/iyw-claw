
import { isDeepStrictEqual } from "node:util"
import { load, save } from "./storage.mjs"
import { newCursor, advanceRun } from "./runner.mjs"
import { interrupt, record } from "./run-report.mjs"

const EXPIRES = 15 * 60_000
const STOPPED = "采集已停止或已在其他窗口更新，请同步后重试"
const STALE = "任务内容与确认时不一致，请重新绑定"
const SAME_PLAN = ["id", "mode", "cron", "slots", "timezone", "revision", "model", "agent"]

function checkedTask(state, request) {
  const task = state.tasks.find((entry) => entry.id === request.task)
  if (!task?.recipe || task.source === "import") throw Error("请先在插件中保存采集任务")
  if (!request.ticket) throw Error(STOPPED)
  if (request.operation === "stop" || request.operation === "finish") return task
  verifyRange(task, request)
  return task
}

function verifyRange(task, request) {
  if (request.plan.mode !== "once") {
    const bound = task.plan
    if ((bound?.modelChannel || "") !== (request.plan.modelChannel || "")) throw Error(STALE)
    if (!bound || SAME_PLAN.some((key) => !isDeepStrictEqual(bound[key], request.plan[key]))) throw Error(STALE)
  }
  if (request.operation !== "inspect" && !isDeepStrictEqual(request.page.recipe, task.recipe)) throw Error(STALE)
}

function start(state, task, request) {
  if (task.recovery?.until > Date.now()) throw Error("该任务正在补采单页，请等待本次补采结束")
  delete task.recovery
  if (task.running) {
    if (Date.now() - task.running.updated < EXPIRES) throw Error("上一次采集尚未结束，请稍后再试")
    interrupt(task, "运行中断，请核对已写入的数据与调用记录")
  }
  const { mode, model, modelChannel } = request.plan
  task.running = { ticket:request.ticket, mode, model, modelChannel, started:Date.now(), updated:Date.now() }
  task.due = mode === "remind"
  if (task.due) {
    if (request.operation !== "remind") throw Error(STALE)
    record(task, "succeeded", "已到提醒时间，等待手动查询")
    return { due:true }
  }
  if (request.operation !== "begin") throw Error(STALE)
  return advanceRun({ task, state, cursor:newCursor(task.recipe, request.page.readBatchSize) })
}

function processStep(state, request) {
  const task = checkedTask(state, request)
  if (request.operation === "inspect") return { ticket:task.running?.ticket, recipe:task.recipe }
  if (["begin", "remind"].includes(request.operation)) return start(state, task, request)
  if (task.running?.ticket !== request.ticket) throw Error(STOPPED)
  if (request.operation === "step") {
    return advanceRun({ state, task, cursor:request.page.cursor }, request.page.result)
  }
  return endRun(task, request)
}

function endRun(task, request) {
  const stopped = request.operation === "stop" || request.page?.cancelled === true
  if (!stopped && request.operation !== "finish") throw Error("未知采集操作")
  const reason = stopped ? "已停止，已发出的请求可能产生费用" : String(request.page.reason || "未能完成采集").slice(0, 200)
  interrupt(task, reason, stopped)
  const { status, summary } = task.runs[0]
  return { stopped:true, status, summary }
}

// 冲突只重做已取得结果的本地合并，不能重试外部计费请求。
export async function processCollection(request) {
  const tries = 3
  for (let attempt = 0; attempt < tries; attempt++) {
    const state = await load()
    const result = processStep(state, structuredClone(request))
    if (request.operation === "inspect") return result
    try {
      await save(state)
      return result
    } catch (error) {
      if (!error.message.startsWith("另一窗口") || attempt === tries - 1) throw error
    }
  }
  throw Error(STOPPED)
}
