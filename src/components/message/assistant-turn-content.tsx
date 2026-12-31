"use client"

import { memo, useMemo } from "react"
import { useProjectChat } from "@/components/workbench/apps/project-chat"
import { useTranslations } from "next-intl"
import { AgentIcon } from "@/components/agent-icon"
import { AssistantProcessSurface } from "./assistant-process-surface"
import {
  AssistantCurrentActivity,
  AssistantMonitorStatus,
} from "./assistant-current-activity"
import { ContentPartsRenderer } from "./content-parts-renderer"
import { ArtworkResults } from "./artwork-results"
import { findImageRegistrationIssue } from "./assistant-turn-process"
import {
  buildAssistantTimeline,
  hasActiveProcess,
  type AssistantTimelineSection,
} from "./assistant-turn-timeline"
import {
  ImageArtifactRegistrationNotice,
  ImageGenerationNotices,
} from "./assistant-turn-status"
import type { AdaptedContentPart } from "@/lib/adapters/ai-elements-adapter"
import type { ConversationDisplayMode } from "@/lib/conversation-display-preferences"
import type { AgentType } from "@/lib/types"
import { useConversationActivityAnchor } from "./conversation-activity-visibility"
import { AssistantTurnArchive } from "./assistant-turn-archive"
import { useSettledTurnCompletion } from "./use-settled-turn-completion"
import type { TurnCompletion } from "@/lib/turn-completion"
import { resolveTurnPresentation } from "./assistant-turn-completion"
import "./conversation-presentation.css"

interface AssistantTurnContentProps {
  agentType: AgentType
  parts: AdaptedContentPart[]
  entranceKey: string
  animationEnabled: boolean
  isResponseComplete: boolean
  completion?: TurnCompletion | null
  displayMode: ConversationDisplayMode
  collapseCompletedTurn: boolean
  autoOpenErrors: boolean
  conversationId: number
  durationMs?: number | null
  isLatest?: boolean
}

function AssistantIdentity({ agentType }: { agentType: AgentType }) {
  const t = useTranslations("Folder.chat.messageList")
  return (
    <div className="flex items-center gap-2 text-sm font-semibold">
      <AgentIcon
        agentType={agentType}
        className="size-6 rounded-full bg-muted p-0.5"
      />
      <span>{t("assistantName")}</span>
    </div>
  )
}

export const AssistantTurnContent = memo(function AssistantTurnContent(
  props: AssistantTurnContentProps
) {
  const { contentRef, complete } = useSettledTurnCompletion(
    props.isResponseComplete
  )
  const quick = useProjectChat()?.quick
  const sections = useMemo(() => {
    const items = buildAssistantTimeline(props.parts, complete)
    return quick ? items.filter((item) => item.retainOnCompletion) : items
  }, [props.parts, complete, quick])
  const issue = useMemo(
    () => findImageRegistrationIssue(props.parts),
    [props.parts]
  )
  return (
    <div
      ref={contentRef}
      className="conversation-assistant-turn space-y-3"
      data-animate={props.animationEnabled}
    >
      <div className="conversation-assistant-header">
        <AssistantIdentity agentType={props.agentType} />
        {!quick && props.isLatest && !props.isResponseComplete && (
          <AssistantCurrentActivity
            conversationId={props.conversationId}
            parts={props.parts}
            animationEnabled={props.animationEnabled}
          />
        )}
      </div>
      <AssistantTimeline
        {...props}
        isResponseComplete={complete}
        sections={sections}
      />
      <ImageGenerationNotices parts={props.parts} />
      <ArtworkResults
        parts={props.parts}
        conversationId={props.conversationId}
        live={Boolean(props.isLatest && !props.isResponseComplete)}
      />
      {issue && <ImageArtifactRegistrationNotice state={issue} />}
      {!quick && props.isLatest && (
        <AssistantMonitorStatus
          parts={props.parts}
          conversationId={props.conversationId}
        />
      )}
    </div>
  )
})

function AssistantTimeline(
  props: AssistantTurnContentProps & { sections: AssistantTimelineSection[] }
) {
  const quick = useProjectChat()?.quick
  if (quick)
    return props.sections.map((section, index) => (
      <AssistantTimelineSectionView
        key={section.key}
        {...props}
        section={section}
        latest={index === props.sections.length - 1}
        expanded={false}
      />
    ))
  return (
    <AssistantTurnArchive
      sections={props.sections}
      complete={props.isResponseComplete}
      collapse={props.collapseCompletedTurn && props.displayMode !== "full"}
      foldSegments={props.displayMode !== "full"}
      durationMs={props.durationMs}
      outcome={resolveTurnPresentation(props.parts, props.completion)}
      isLatest={props.isLatest}
      renderSection={(section, index, expanded) => (
        <AssistantTimelineSectionView
          {...props}
          section={section}
          latest={index === props.sections.length - 1}
          expanded={expanded}
        />
      )}
    />
  )
}

function AssistantTimelineSectionView(
  props: AssistantTurnContentProps & {
    section: AssistantTimelineSection
    latest: boolean
    expanded: boolean
  }
) {
  const { section } = props
  const entranceKey = props.entranceKey + ":timeline:" + section.key
  if (section.kind === "process")
    return <AssistantProcessSection {...props} entranceKey={entranceKey} />
  const streaming = !props.isResponseComplete && props.latest
  return (
    <div
      className="assistant-turn-summary"
      data-streaming={streaming && props.animationEnabled}
    >
      <AssistantSectionContent
        {...props}
        section={section}
        streaming={streaming}
        entranceKey={entranceKey}
      />
      {props.isLatest && props.latest && (
        <AssistantOutputAnchor complete={props.isResponseComplete} />
      )}
    </div>
  )
}

function AssistantSectionContent(
  props: AssistantTurnContentProps & {
    section: AssistantTimelineSection
    streaming: boolean
  }
) {
  return (
    <ContentPartsRenderer
      parts={props.section.parts}
      role="assistant"
      entranceKey={props.entranceKey}
      animationEnabled={props.animationEnabled}
      conversationId={props.conversationId}
      intelligentUiStreaming={props.streaming}
    />
  )
}

function AssistantOutputAnchor({ complete }: { complete: boolean }) {
  const ref = useConversationActivityAnchor("output")
  return (
    <div
      ref={ref}
      className="conversation-output-anchor"
      data-streaming={!complete}
      aria-hidden="true"
    />
  )
}

function AssistantProcessSection(
  props: AssistantTurnContentProps & {
    section: AssistantTimelineSection
    latest: boolean
    expanded: boolean
  }
) {
  return (
    <AssistantProcessSurface
      {...props}
      inline
      parts={props.section.parts}
      isResponseComplete={
        props.isResponseComplete ||
        (!props.latest && !hasActiveProcess(props.section.parts))
      }
      collapseCompletedTurn={!props.expanded && props.collapseCompletedTurn}
      durationMs={null}
    />
  )
}
