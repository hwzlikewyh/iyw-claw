"use client"

import type { Editor } from "@tiptap/core"
import { Sparkles } from "lucide-react"
import { useTranslations } from "next-intl"

import {
  DropdownMenuItem,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
} from "@/components/ui/dropdown-menu"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { builtinScenarios } from "./builtin-scenarios"
import { scenarioTemplateToInlineContent } from "./composer/scenario-template"
import { DropdownRadioItemContent } from "./dropdown-radio-item-content"
import { useScenarioPreferences } from "./scenario-preferences"

function insertTemplate(editor: Editor, template: string, label: string) {
  if (editor.isDestroyed || !editor.isEditable) return
  const content = scenarioTemplateToInlineContent(template, [
    { key: "goal", label, type: "input", required: true },
  ])
  if (!editor.isEmpty) content.unshift({ type: "hardBreak" })
  editor.chain().focus("end").insertContent(content).run()
}

export function QuickCreateMenu({ editor }: { editor: Editor | null }) {
  const t = useTranslations("Folder.chat.messageInput.quickCreate")
  const { preferences } = useScenarioPreferences()
  const visible = useBrandVisibility()
  const actions = builtinScenarios(preferences, visible)
  if (!actions.length) return null

  return (
    <DropdownMenuSub>
      <DropdownMenuSubTrigger disabled={!editor}>
        <Sparkles className="size-4" />
        {t("title")}
      </DropdownMenuSubTrigger>
      <DropdownMenuSubContent
        className="w-72 max-w-[calc(100vw-1rem)] overflow-y-auto"
        style={{
          maxHeight: "var(--radix-dropdown-menu-content-available-height)",
        }}
      >
        {actions.map(({ key, icon: Icon, prompt }) => (
          <DropdownMenuItem
            key={key}
            textValue={t(`${key}.title`)}
            onSelect={() => {
              if (!editor) return
              const template =
                prompt ||
                t("template", {
                  request: t(`${key}.request`),
                  goal: "{{goal}}",
                })
              insertTemplate(editor, template, t(`${key}.field`))
            }}
          >
            <Icon className="size-4" />
            <DropdownRadioItemContent
              label={t(`${key}.title`)}
              description={t(`${key}.summary`)}
            />
          </DropdownMenuItem>
        ))}
      </DropdownMenuSubContent>
    </DropdownMenuSub>
  )
}
