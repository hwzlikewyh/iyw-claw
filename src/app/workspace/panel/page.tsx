"use client"

import { Suspense } from "react"
import { useSearchParams } from "next/navigation"
import { AutomationsPage } from "@/components/automations/automations-page"
import { LibraryPage } from "@/components/library/library-page"
import { ResourcePage } from "@/components/resources/resource-page"
import { SkillMarketPage } from "@/components/skills/skill-market-page"
import { NativeWorkspacePreview } from "@/components/files/native-workspace-preview"
import { NativeConversationTools } from "@/components/layout/native-conversation-tools"

import { NativeArtifactPreview } from "@/components/files/native-artifact-preview"
import { NativeSessionManager } from "@/components/conversations/native-session-manager"

function WorkbenchPanel() {
  const params = useSearchParams()
  const section = params.get("section")
  switch (section) {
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
