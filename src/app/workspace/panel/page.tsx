"use client"

import { Suspense } from "react"
import { useSearchParams } from "next/navigation"
import { AutomationsPage } from "@/components/automations/automations-page"
import { LibraryPage } from "@/components/library/library-page"
import { ResourcePage } from "@/components/resources/resource-page"
import { SkillMarketPage } from "@/components/skills/skill-market-page"
import { NativeArtworkPreview } from "@/components/files/native-artwork-preview"
import { NativeWorkspacePreview } from "@/components/files/native-workspace-preview"
import { NativeConversationTools } from "@/components/layout/native-conversation-tools"

import { NativeConnectorTerminal } from "@/components/terminal/native-connector-terminal"
import { NativeArtifactPreview } from "@/components/files/native-artifact-preview"
import { NativeSessionManager } from "@/components/conversations/native-session-manager"
import { NativeSessionAction } from "@/components/conversations/native-session-action"

import { PluginAppContent } from "@/components/message/plugin-app-content"
import { NativeConversationShare } from "@/components/share/native-conversation-share"

function WorkbenchPanel() {
  const params = useSearchParams()
  const section = params.get("section")
  switch (section) {
    case "connector-terminal": {
      const view = params.get("view")
      if (!view || !/^[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$/.test(view)) return null
      return <NativeConnectorTerminal key={view} view={view} />
    }
    case "artwork":
      return <NativeArtworkPreview />
    case "conversation-share":
      return <NativeConversationShare conversationId={Number(params.get("conversation"))}
        agent={params.get("agent") ?? ""} view={params.get("view") ?? ""} />
    case "inline-plugin": {
      const conversation = Number(params.get("conversation"))
      const instance = params.get("instance")
      const tool = params.get("tool")
      const view = params.get("view")
      if (!Number.isSafeInteger(conversation) || conversation <= 0 || !instance || !tool || !view) return null
      return <PluginAppContent instanceId={instance} toolCallId={tool} conversationId={conversation} nativeView={view} />
    }
    case "session-action":
      return <NativeSessionAction id={Number(params.get("conversation"))}
        action={params.get("action") ?? ""} view={params.get("view") ?? ""} />
    case "artifacts":
    case "auxiliary":
      return <NativeConversationTools key={params.toString()} section={section}
        folder={Number(params.get("folder"))} conversation={Number(params.get("conversation"))}
        agent={params.get("agent") ?? ""} view={params.get("view") ?? ""} />
    case "artifact":
      return (
        <NativeArtifactPreview
          key={params.toString()}
          id={Number(params.get("id"))}
          conversationId={Number(params.get("conversation"))}
          view={params.get("view") ?? ""}
        />
      )
    case "sessions":
      return <NativeSessionManager />
    case "automations":
      return <AutomationsPage />
    case "connectors":
      return <SkillMarketPage initialSection="connectors" />
    case "skills":
      return <SkillMarketPage />
    case "resources":
      return <ResourcePage />
    case "library":
      return <LibraryPage />
    case "file":
      return (
        <NativeWorkspacePreview
          key={params.toString()}
          folderId={Number(params.get("folder"))}
          path={params.get("file") ?? ""}
        />
      )
    default:
      return null
  }
}

export default function NativePanelPage() {
  return (
    <Suspense>
      <WorkbenchPanel />
    </Suspense>
  )
}
