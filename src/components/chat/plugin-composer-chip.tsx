"use client"

import { useEditorState } from "@tiptap/react"
import type { Editor } from "@tiptap/core"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { usePluginPresentation } from "@/components/layout/plugin-presentation"
import { requestPluginApplicationOpen } from "@/lib/plugin-preparation-events"
import {
  clearComposerPlugin,
  usePluginComposerContext,
} from "@/lib/plugin-composer-context"
import {
  composerSources,
  removeComposerSource,
} from "./composer/source-references"
import { ComposerSourceChip } from "./composer-source-chip"

export function PluginComposerChip({
  tabId,
  editor = null,
}: {
  tabId?: string | null
  editor?: Editor | null
}) {
  const t = useTranslations("PluginPanels")
  const items = usePluginPresentation()
  const plugins = usePluginComposerContext((state) =>
    tabId ? state.entries[tabId]?.plugins : undefined
  )
  const references =
    useEditorState({
      editor,
      selector: ({ editor }) => composerSources(editor),
    }) ?? []
  const sources = [...references]
  for (const app of plugins ?? []) {
    if (!sources.some((s) => s.kind === "plugin" && s.slug === app.pluginSlug))
      sources.push({ kind: "plugin", slug: app.pluginSlug, label: app.label })
  }
  return (
    <>
      {sources.map((source) => {
        const panel =
          source.kind === "plugin"
            ? plugins?.find((p) => p.pluginSlug === source.slug)
            : undefined
        const item =
          items.get(
            source.marketId ? "market:" + source.marketId : source.slug
          ) ?? items.get(source.slug)
        const label = item?.label.trim() || source.label
        return (
          <ComposerSourceChip
            key={source.kind + ":" + source.slug}
            kind={source.kind}
            label={label}
            src={item?.iconUrl}
            onOpen={
              panel?.appKey.trim()
                ? () => {
                    if (!requestPluginApplicationOpen(panel))
                      toast.error(t("openUnavailable"))
                  }
                : undefined
            }
            removeLabel={t("removeSelection", { name: label })}
            onRemove={() => {
              removeComposerSource(editor, source)
              if (panel && tabId) clearComposerPlugin(tabId, panel.pluginId)
            }}
          />
        )
      })}
    </>
  )
}
