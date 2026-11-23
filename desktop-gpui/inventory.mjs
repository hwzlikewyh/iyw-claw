import { execFileSync } from "node:child_process"
import { createRequire } from "node:module"
import { mkdirSync, writeFileSync } from "node:fs"
import { posix } from "node:path"

const require = createRequire(import.meta.url)
const ts = require("typescript")
const base = process.argv[2] || "HEAD"
const paths = execFileSync("git", ["ls-tree", "-r", "--name-only", base, "src"], {encoding:"utf8"}).split("\n")
const sourcePaths = paths.filter(path => /\.[cm]?[jt]sx?$/.test(path) && !/\.(?:test|spec)\./.test(path))
const sources = new Set(sourcePaths)
const modules = new Map()
const requests = sourcePaths.map(path=>base+":"+path).join("\n")+"\n"
const blobs = execFileSync("git",["cat-file","--batch"],{input:requests,maxBuffer:128*1024*1024})
let position = 0

function resolveImport(owner, name) {
  const prefix = name.startsWith("@/") ? "src/" + name.slice(2) :
    name.startsWith(".") ? posix.normalize(posix.join(posix.dirname(owner), name)) : ""
  return prefix && ["", ".ts", ".tsx", ".js", "/index.ts", "/index.tsx"].map(suffix=>prefix+suffix).find(path=>sources.has(path))
}

function inspect(path) {
  const end=blobs.indexOf(10,position)
  const match=/^[a-f0-9]+ blob (\d+)$/.exec(blobs.toString("ascii",position,end))
  if(!match)throw Error("缺少源文件 "+path)
  const content=blobs.toString("utf8",end+1,end+1+Number(match[1]))
  position=end+Number(match[1])+2
  const file = ts.createSourceFile(path,content,ts.ScriptTarget.Latest,true,
    path.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const data = { deps:new Set(), controls:new Set(), hooks:new Set(), commands:new Set(), actions:new Set() }
  const link = text => { const dep=resolveImport(path,text); if(dep)data.deps.add(dep) }
  function visit(node) {
    if ((ts.isImportDeclaration(node)||ts.isExportDeclaration(node)) && node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) link(node.moduleSpecifier.text)
    if (ts.isJsxOpeningElement(node)||ts.isJsxSelfClosingElement(node)) {
      const name=node.tagName.getText(file)
      if (/^[A-Z]/.test(name)) data.controls.add(name)
      for(const a of node.attributes.properties)
        if(ts.isJsxAttribute(a)&&/^on[A-Z]/.test(a.name.getText(file)))data.actions.add(a.name.getText(file))
    }
    if(ts.isCallExpression(node)) {
      const name=ts.isPropertyAccessExpression(node.expression)?node.expression.name.text:node.expression.getText(file)
      const first=node.arguments[0]
      if (/^use[A-Z]\w*$/.test(name))data.hooks.add(name)
      if(first&&ts.isStringLiteral(first)) {
        if(node.expression.kind===ts.SyntaxKind.ImportKeyword)link(first.text)
        if(["call","invoke","subscribe","listen"].includes(name))data.commands.add(first.text)
      }
    }
    ts.forEachChild(node,visit)
  }
  visit(file)
  return data
}

for(const path of sourcePaths)modules.set(path,inspect(path))
const routes=new Map()
for(const route of sourcePaths.filter(path=>/^src\/app\/.*(?:page|layout)\.tsx$/.test(path))){
  const seen=new Set()
  const pending=[route]
  while(pending.length){
    const path=pending.pop()
    if(seen.has(path))continue
    seen.add(path)
    if(!routes.has(path))routes.set(path,new Set())
    routes.get(path).add(route.replace("src/app/","").replace(/\.tsx$/,""))
    pending.push(...modules.get(path).deps)
  }
}
const frontend=sourcePaths.filter(path=>path.endsWith(".tsx"))
const entries=frontend.map(path=>{
  const {deps,controls,hooks,commands,actions}=modules.get(path)
  return {path,roots:[...(routes.get(path)||[])].sort(),controls:[...controls],hooks:[...hooks],
    actions:[...actions],commands:[...commands],localImports:[...deps].sort()}
})
const output=process.argv[3]
if (!output) process.stdout.write(entries.map(row=>JSON.stringify(row)).join("\n")+"\n")
else {
  mkdirSync(output,{recursive:true})
  const groups=Map.groupBy(entries, row=>row.path.startsWith("src/components/")?row.path.split("/")[2]:row.path.split("/")[1])
  const index=["# 前端逐文件核对索引","","基线提交 `"+execFileSync("git",["rev-parse",base],{encoding:"utf8"}).trim()+"`。共 "+entries.length+" 个产品 TSX 文件。每行列出从该版本源码提取的子组件、状态 Hook、交互回调、直接调用的命令。这里的条目表示原界面存在的行为，完成情况以人工操作验收为准。",""]
  for (const [group,rows] of groups) {
    const filename=group+".md"
    index.push("- ["+group+"]("+filename+") · "+rows.length)
    const cell = values=>values.map(v=>"`"+v.replaceAll("|","\\|")+"`").join("、")||"—"
    const lines=["# "+group,"","| 源文件 | 子组件 | 状态与副作用 | 交互 | 直接命令或订阅 |","| --- | --- | --- | --- | --- |"]
    for (const row of rows)lines.push("| ["+row.path+"]("+posix.relative(output,row.path)+") | "+[row.controls,row.hooks,row.actions,row.commands].map(cell).join(" | ")+" |")
    writeFileSync(posix.join(output,filename),lines.join("\n")+"\n","utf8")
  }
  writeFileSync(posix.join(output,"README.md"),index.join("\n")+"\n","utf8")
  console.log(entries.length+" files, "+groups.size+" groups")
}
