import { readFile } from "node:fs/promises"

const read = (file) => readFile(new URL("./widget/" + file, import.meta.url), "utf8")

export async function html(bridge) {
  const scripts = ["common", "targets", "response", "normalize", "comment-page", "references", "guidance", "models", "model-channels", "analysis", "inbox", "reconcile", "imports", "manual", "draft-tools", "plans", "task-ops", "task-fields", "tasks", "recovery", "run-log", "task-view", "views", "detail", "review", "actions"]
  const code = await Promise.all([bridge ?? read("bridge.js"), ...scripts.map((file) => read(file + ".js"))])
  const styles = await Promise.all(["base.css", "inbox.css", "tasks.css", "runs.css", "models.css"].map(read))
  return (await read("panel.html")).replace("/*styles*/", () => styles.join("\n"))
    .replace("/*scripts*/", () => code.join("\n;\n").replaceAll("</script", "<\\/script"))
}
