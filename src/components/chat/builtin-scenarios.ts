import type { Scenario, ScenarioCatalog } from "@/lib/types"

export const BUILTIN_CATEGORY = "iyw-local-actions"

const actions = [
  [
    "create-skill",
    "创建技能",
    "将重复工作整理成可复用的技能",
    "sparkles",
    "工作流程和预期结果",
    "请用 skill-creator 创建本地技能，写好触发条件、执行步骤和输入输出示例，校验 SKILL.md 和资源引用。",
  ],
  [
    "create-plugin",
    "创建插件",
    "组合技能、工具和配置，生成插件包",
    "package",
    "插件功能与目标平台",
    "请用 plugin-creator 创建本地插件，落实所需功能，校验清单、依赖和入口，附安装与使用说明。",
  ],
  [
    "create-connector",
    "创建连接器",
    "接入已有服务或开发 MCP 工具",
    "network",
    "服务、接口文档与所需操作",
    "请按原助理能力网关的本地创建流程生成 MCP 连接器，核对官方协议与最小权限，提供配置示例、启动方式和只读验证结果。",
  ],
  [
    "review",
    "工作汇报",
    "根据工作记录制作进度汇报",
    "chart",
    "周期、受众及工作记录",
    "请制作可编辑的工作汇报 PPT，核对目标、进度、风险和下一步。",
  ],
  [
    "training",
    "培训课件",
    "设计分步演示、练习和答案",
    "briefcase",
    "主题、学员和时长",
    "请制作可编辑的培训课件 PPT，包括案例、操作演示和练习答案。",
  ],
  [
    "proposal",
    "方案对比",
    "比较成本、风险和实施条件",
    "barChart3",
    "方案与决策标准",
    "请制作方案对比 PPT，按统一标准比较选项，标出假设、风险和建议。",
  ],
  [
    "minutes",
    "会议纪要",
    "整理决议、负责人和截止日期",
    "fileText",
    "会议记录或转写稿",
    "请生成 Word 会议纪要，区分提议和决议，列出行动项并标明未确定的信息。",
  ],
  [
    "tracker",
    "项目跟踪表",
    "汇总任务进度和逾期提醒",
    "clipboard",
    "任务、日期和负责人",
    "请制作 Excel 项目跟踪表，设置逾期判断和进度汇总，并核对公式。",
  ],
] as const

const localScenarios: Scenario[] = actions.map(
  ([slug, displayName, summary, icon, label, request], sortOrder) => ({
    id: BUILTIN_CATEGORY + "-" + slug,
    categoryKey: BUILTIN_CATEGORY,
    slug,
    displayName,
    summary,
    icon,
    tone: null,
    sortOrder,
    promptTemplate:
      request +
      "需求为 {{goal}}。请直接生成并检查本地成果，返回路径和使用方法。未经授权不上传、发布或启用。",
    variables: [{ key: "goal", label, type: "input", required: true }],
    skillPackageId: "0",
    skillPackageSlug: "",
    skillPackageVersion: "",
  })
)

export function withBuiltinScenarios(
  remote: ScenarioCatalog | null
): ScenarioCatalog {
  const categories = remote?.categories ?? []
  const scenarios = remote?.scenarios ?? []
  const existing = new Set(scenarios.map((item) => item.id))
  const additions = localScenarios.filter((item) => !existing.has(item.id))
  const category = {
    key: BUILTIN_CATEGORY,
    id: BUILTIN_CATEGORY,
    displayName: "快捷创建",
    icon: "sparkles",
    sortOrder: categories.length,
  }
  return {
    revision: remote?.revision ?? "local",
    categories: categories.some((item) => item.key === BUILTIN_CATEGORY)
      ? categories
      : [...categories, category],
    scenarios: [...scenarios, ...additions],
  }
}
