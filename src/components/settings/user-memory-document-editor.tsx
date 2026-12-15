"use client"

import { useState } from "react"
import { Code, List, Network } from "lucide-react"
import { useTranslations } from "next-intl"

import { Textarea } from "@/components/ui/textarea"
import { Button } from "@/components/ui/button"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import {
  getUserMemoryDocument,
  userMemoryLineCount,
  USER_MEMORY_DOCUMENTS,
  type UserMemoryDocumentId,
  type UserMemoryDraft,
  type UserMemorySettingsSnapshot,
} from "@/lib/user-memory-documents"
import { useCloudVersion } from "./user-memory-cloud"
import { UserMemoryEntriesPanel } from "./user-memory-entries-panel"

interface UserMemoryDocumentEditorProps {
  activeDocumentId: UserMemoryDocumentId
  settings: UserMemorySettingsSnapshot
  draft: UserMemoryDraft
  markerProtected: Record<UserMemoryDocumentId, boolean>
  dirty: boolean
  saving: boolean
  onDocumentChange: (documentId: UserMemoryDocumentId) => void
  onDraftChange: (draft: UserMemoryDraft) => void
  onEntryUpdated: () => void
}

type EditorView = UserMemoryDocumentEditorProps & {
  document: ReturnType<typeof getUserMemoryDocument>
  content: string
  markerLocked: boolean
  readonly: boolean
}

function DocumentEditorHeader({
  activeDocumentId,
  onDocumentChange,
}: Pick<EditorView, "activeDocumentId" | "onDocumentChange">) {
  const t = useTranslations("UserMemorySettings")
  return (
    <div className="border-b px-4 py-3">
      <Tabs
        value={activeDocumentId}
        onValueChange={(value) =>
          onDocumentChange(value as UserMemoryDocumentId)
        }
        aria-label={t("manual.title")}
      >
        <TabsList className="grid w-full grid-cols-3">
          {USER_MEMORY_DOCUMENTS.map((item) => (
            <TabsTrigger key={item.id} value={item.id}>
              {t(item.labelKey)}
            </TabsTrigger>
          ))}
        </TabsList>
      </Tabs>
    </div>
  )
}

function DocumentEditorMeta({
  settings,
  activeDocumentId,
  document,
  content,
  dirty,
  readonly,
  markerLocked,
}: Pick<
  EditorView,
  | "settings"
  | "activeDocumentId"
  | "document"
  | "content"
  | "dirty"
  | "readonly"
  | "markerLocked"
>) {
  const t = useTranslations("UserMemorySettings")
  const snapshot = settings.documents[activeDocumentId]
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
      <span className="min-w-0 truncate font-mono">
        {snapshot.path ?? document.fileName}
      </span>
      <span className="flex flex-wrap items-center gap-3">
        {dirty && <span className="text-amber-500">{t("dirty")}</span>}
        {readonly && <span className="text-red-400">{t("readonly")}</span>}
        {markerLocked && (
          <span className="text-amber-500">{t("markerProtected")}</span>
        )}
        <span>
          {t("stats", {
            chars: content.length,
            lines: userMemoryLineCount(content),
          })}
        </span>
      </span>
    </div>
  )
}

function DocumentEditorBody(view: EditorView) {
  const t = useTranslations("UserMemorySettings")
  const updateContent = (content: string) =>
    view.onDraftChange({
      ...view.draft,
      documents: {
        ...view.draft.documents,
        [view.activeDocumentId]: {
          ...view.draft.documents[view.activeDocumentId],
          content,
        },
      },
    })
  return (
    <div className="space-y-3 p-4">
      <DocumentEditorMeta {...view} />
      {view.markerLocked && (
        <p className="rounded-md border border-amber-500/30 bg-amber-500/5 px-3 py-2 text-xs text-amber-500">
          {t("markerProtectedHint")}
        </p>
      )}
      <Textarea
        value={view.content}
        onChange={(event) => updateContent(event.target.value)}
        placeholder={t(view.document.placeholderKey)}
        disabled={view.readonly || view.markerLocked || view.saving}
        className="min-h-72 resize-y font-mono text-sm leading-6"
      />
    </div>
  )
}

type View = "entries" | "map" | "source"

export function UserMemoryDocumentEditor(props: UserMemoryDocumentEditorProps) {
  const version = useCloudVersion()
  const [view, setView] = useState<View>("entries")
  const editor: EditorView = {
    ...props,
    document: getUserMemoryDocument(props.activeDocumentId),
    content: props.draft.documents[props.activeDocumentId].content,
    markerLocked: props.markerProtected[props.activeDocumentId] ?? false,
    readonly:
      props.settings.documents[props.activeDocumentId].readonly ?? false,
  }
  return (
    <section className="overflow-hidden rounded-md border bg-card">
      <DocumentEditorHeader
        activeDocumentId={props.activeDocumentId}
        onDocumentChange={props.onDocumentChange}
      />
      <EditorViewButtons
        view={view}
        onChange={setView}
        saving={props.saving}
        dirty={props.dirty}
      />
      {view !== "source" ? (
        <UserMemoryEntriesPanel
          key={`${props.activeDocumentId}:${props.settings.revision}:${version}`}
          showMap={view === "map"}
          document={props.activeDocumentId}
          disabled={props.saving || props.dirty}
          onUpdated={props.onEntryUpdated}
        />
      ) : (
        <DocumentEditorBody {...editor} />
      )}
    </section>
  )
}

function EditorViewButtons({
  view,
  onChange,
  saving,
  dirty,
}: {
  view: View
  onChange: (value: View) => void
  saving: boolean
  dirty: boolean
}) {
  const t = useTranslations("UserMemorySettings")
  const modes = [
    ["entries", List, t("map.list")],
    ["map", Network, t("map.title")],
    ["source", Code, t("map.sourceView")],
  ] as const
  return (
    <div
      className="flex flex-wrap items-center gap-1 border-b px-3 py-2"
      role="group"
      aria-label={t("manual.title")}
    >
      {modes.map(([mode, Icon, label]) => (
        <Button
          type="button"
          size="sm"
          key={mode}
          disabled={saving || dirty}
          variant={view === mode ? "secondary" : "ghost"}
          aria-pressed={view === mode}
          onClick={() => onChange(mode)}
        >
          <Icon className="size-4" aria-hidden />
          {label}
        </Button>
      ))}
    </div>
  )
}
