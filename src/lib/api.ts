import { brandVisible } from "./brand-visibility"
import { APP_NAME } from "@/lib/brand"
import { referenceToMarkdown } from "@/components/chat/composer/reference-text"
import { parseFusionFileReference } from "@/components/chat/composer/reference-uri"
import {
  getActiveRemoteConnectionId,
  getShellTransport,
  getTransport,
  isDesktop,
  isRemoteDesktopMode,
  notifyRemoteDesktopUnauthorized,
} from "./transport"
import { getIywClawToken } from "./transport/web-auth"
import { requireFileUploadCapability } from "./transport/capability-policy"
import {
  imageMimeTypeFromPath,
  normalizeChatImageFile,
} from "./chat-image-formats"
import { CHAT_IMAGE_SOURCE_MAX_BYTES } from "./chat-image"
import { notifyWebUnauthorized } from "./transport/web-connection-store"
import { getCurrentEffectiveAppLocale } from "./i18n"
import {
  buildSettingsPath,
  normalizeSettingsSection,
  requestSettingsDialog,
  type OpenSettingsDialogOptions,
  type SettingsSection,
} from "./settings-navigation"
import { TurnBusyError, isTurnInProgressRejection } from "./turn-busy"
import { requestConversationHistory } from "./conversation-history-request"
import { requestTaskArtifacts } from "./task-artifact-request"
import {
  localFileReferenceForPrompt,
  rewriteFileReferencesForPrompt,
} from "./reference-link"
import type { FolderThemeColor } from "./theme-presets"
import type { UsageDashboardStats } from "./usage-stats"
import type {
  UserMemorySettingsSnapshot,
  UserMemoryUpdateRequest,
  UserMemoryUpdateResult,
  UserMemoryCandidateListRequest,
  UserMemoryCandidatePage,
  UserMemoryCandidateResolveRequest,
  UserMemoryCandidateResolutionResult,
  UserMemoryCandidateDeleteRequest,
  UserMemoryCandidateDeleteResult,
  UserMemoryHarvestStatus,
  UserMemoryHarvestRescanResult,
  UserMemoryCandidateIndexRebuildResult,
} from "./user-memory-documents"
import type {
  AppendUserMemoryRequest,
  CorrectUserMemoryRequest,
  CorrectUserMemoryResult,
  UserMemoryAppendResult,
} from "./user-memory-actions"
import type {
  AgentType,
  ReplacementResult,
  AgentInputItem,
  AgentInputPayload,
  AgentStorageStatus,
  AgentStorageRootValidation,
  AgentDelegationDefaults,
  AgentOptionsSnapshot,
  Automation,
  AutomationRun,
  AutomationDraft,
  AutomationTemplateInfo,
  AutomationDraftSource,
  ConversationSummary,
  ConversationDetail,
  ConversationContextPrimer,
  DbConversationDetail,
  FolderInfo,
  AgentStats,
  SidebarData,
  ConnectionInfo,
  ConversationConnectionInfo,
  LiveSessionSnapshot,
  FeedbackItem,
  QuestionAnswer,
  AcpAgentInfo,
  AcpAgentStatus,
  AgentVersionCenterSnapshot,
  AgentVersionHistory,
  AgentVersionOperationResult,
  AgentSkillScope,
  AgentSkillLayout,
  AgentSkillSyncMode,
  AgentSkillItem,
  AgentSkillFile,
  AgentSkillsListResult,
  AgentSkillContent,
  SkillInventorySnapshot,
  SkillActivationSetRequest,
  SkillActivationSetResult,
  SkillMutationResult,
  SkillReconcileRequest,
  SkillTakeOverRequest,
  ExpertListItem,
  ExpertInstallStatus,
  LinkOp,
  LinkOpResult,
  ManagedSkillFamily,
  ManagedSkillFamilyState,
  ManagedSkillGlobalState,
  ManagedSkillSyncReport,
  AgentReachChannel,
  AgentReachConfigKey,
  InternetChannelStatus,
  InternetSkillSyncReport,
  InternetToolId,
  InternetToolInfo,
  InternetToolSkill,
  OpencliDoctorResult,
  SupportedBrowser,
  FolderHistoryEntry,
  FolderDetail,
  CreateChatConversationResult,
  CreateChatDirResult,
  WorktreeResolution,
  DbConversationSummary,
  ImportResult,
  OpenedTab,
  OpenedTabsSnapshot,
  SaveTabsOutcome,
  GitStatusEntry,
  GitBranchList,
  GitHeadInfo,
  GitPullResult,
  GitPushResult,
  GitPushInfo,
  GitMergeResult,
  GitRebaseResult,
  GitResetMode,
  GitConflictFileVersions,
  GitCommitResult,
  GitRemote,
  GitStashEntry,
  PreflightResult,
  FolderCommand,
  TerminalInfo,
  PromptInputBlock,
  FileTreeNode,
  DirectoryEntry,
  DirectoryItem,
  UploadAttachmentResult,
  FilePreviewContent,
  FileEditContent,
  FileSaveResult,
  WorkspaceSnapshotResponse,
  GitLogResult,
  SystemLanguageSettings,
  IywAccountProfile,
  IywWechatPollingResult,
  IywWechatQrcode,
  SystemProxySettings,
  SystemRenderingSettings,
  SkillAutoUpdateSettings,
  LogSettings,
  LogSettingsView,
  LogRecord,
  LogFileInfo,
  GitCredentials,
  GitDetectResult,
  GitSettings,
  GitHubAccountsSettings,
  GitHubTokenValidation,
  McpAppType,
  LocalMcpServer,
  McpMarketplaceProvider,
  McpMarketplaceItem,
  McpMarketplaceServerDetail,
  ChatChannelInfo,
  ChannelStatusInfo,
  ChatChannelMessageLog,
  ChannelReadinessReport,
  ChannelDiagnostic,
  WebhookConfig,
  ChatNaturalRouterConfig,
  ChatNaturalRouterConfigInput,
  ModelProviderInfo,
  UpdateModelProviderResult,
  PluginCheckSummary,
  OpenCodeCatalogProvider,
  QuickMessage,
  ScenarioCatalog,
  OfficecliInfo,
  OfficecliSkill,
  SkillSyncReport,
  RuntimeBootstrapReport,
  BootstrapInitStatusReport,
  AnnouncementItem,
  AnnouncementState,
} from "./types"

export async function listConversations(params?: {
  agent_type?: AgentType | null
  search?: string | null
  sort_by?: string | null
  folder_path?: string | null
}): Promise<ConversationSummary[]> {
  return getTransport().call("list_conversations", {
    agentType: params?.agent_type ?? null,
    search: params?.search ?? null,
    sortBy: params?.sort_by ?? null,
    folderPath: params?.folder_path ?? null,
  })
}

export async function getConversation(
  agentType: AgentType,
  conversationId: string
): Promise<ConversationDetail> {
  return getTransport().call("get_conversation", { agentType, conversationId })
}

export async function listFolders(): Promise<FolderInfo[]> {
  return getTransport().call("list_folders")
}

export async function getStats(): Promise<AgentStats> {
  return getTransport().call("get_stats")
}

export async function getSidebarData(): Promise<SidebarData> {
  return getTransport().call("get_sidebar_data")
}

export async function getUsageDashboard(
  days = 7
): Promise<UsageDashboardStats> {
  return getTransport().call("get_usage_dashboard", { days })
}

// ACP commands

export async function acpConnect(
  agentType: AgentType,
  workingDir?: string,
  sessionId?: string,
  conversationId?: number,
  preferredModeId?: string | null,
  preferredConfigValues?: Record<string, string> | null,
  forceHostRestart = false,
  continuationFromSessionId?: string,
  continuationContext?: string
): Promise<string> {
  return getTransport().call("acp_connect", {
    agentType,
    workingDir: workingDir ?? null,
    sessionId: sessionId ?? null,
    conversationId: conversationId ?? null,
    preferredModeId: preferredModeId ?? null,
    preferredConfigValues: preferredConfigValues ?? null,
    forceHostRestart,
    continuationFromSessionId: continuationFromSessionId ?? null,
    continuationContext: continuationContext ?? null,
  })
}

export async function acpPrompt(
  connectionId: string,
  blocks: PromptInputBlock[],
  folderId: number | null = null,
  conversationId: number | null = null,
  clientMessageId: string | null = null
): Promise<void> {
  const transport = conversationId
    ? await prepareUiInput(conversationId)
    : getTransport()
  const agentBlocks = normalizeAgentInputBlocks(blocks)
  try {
    await transport.call("acp_prompt", {
      connectionId,
      blocks: agentBlocks,
      folderId,
      conversationId,
      clientMessageId,
    })
  } catch (e) {
    if (isTurnInProgressRejection(e)) throw new TurnBusyError()
    throw e
  }
}

function normalizeAgentInputBlocks(
  blocks: PromptInputBlock[]
): PromptInputBlock[] {
  return blocks.flatMap((block): PromptInputBlock[] => {
    if (block.type === "text") {
      return [
        { type: "text", text: rewriteFileReferencesForPrompt(block.text) },
      ]
    }
    if (block.type === "resource_link") {
      const file = parseFusionFileReference(block.uri, block.name)
      if (file) {
        return [{ type: "text", text: referenceToMarkdown(file) }]
      }
      const text = localFileReferenceForPrompt(block.uri)
      if (text) return [{ type: "text", text }]
    }
    return [block]
  })
}

export async function submitAgentInput(
  connectionId: string,
  conversationId: number,
  messageId: string,
  payload: AgentInputPayload
): Promise<AgentInputItem> {
  const transport = await prepareUiInput(conversationId)
  return transport.call("submit_agent_input", {
    connectionId,
    conversationId,
    messageId,
    payload: {
      ...payload,
      blocks: normalizeAgentInputBlocks(payload.blocks),
    },
  })
}

export async function queueAgentInput(
  conversationId: number,
  messageId: string,
  payload: AgentInputPayload
): Promise<AgentInputItem> {
  const transport = await prepareUiInput(conversationId)
  return transport.call("queue_agent_input", {
    conversationId,
    messageId,
    payload: {
      ...payload,
      blocks: normalizeAgentInputBlocks(payload.blocks),
    },
  })
}

async function prepareUiInput(conversationId: number) {
  const transport = getTransport()
  const { uiEnabled } = await import("./intelligent-ui/settings")
  if (uiEnabled()) {
    const { flushUiStates } = await import("./intelligent-ui/state-store")
    await flushUiStates(conversationId).catch((error) => {
      if (uiEnabled()) throw error
    })
  }
  if (transport !== getTransport())
    throw new Error("Connection changed while saving UI state")
  return transport
}

export async function listAgentInputs(
  conversationId: number
): Promise<AgentInputItem[]> {
  return getTransport().call("list_agent_inputs", { conversationId })
}

export async function deleteAgentInput(
  connectionId: string,
  conversationId: number,
  messageId: string
): Promise<AgentInputItem> {
  return getTransport().call("delete_agent_input", {
    connectionId,
    conversationId,
    messageId,
  })
}

export async function reviseAgentInput(
  connectionId: string,
  conversationId: number,
  messageId: string,
  change:
    | { action: "send_now" }
    | { action: "edit"; payload: AgentInputPayload }
): Promise<AgentInputItem> {
  const payload =
    change.action === "edit"
      ? {
          ...change,
          payload: {
            ...change.payload,
            blocks: normalizeAgentInputBlocks(change.payload.blocks),
          },
        }
      : change
  const transport = await prepareUiInput(conversationId)
  return transport.call("revise_agent_input", {
    connectionId,
    conversationId,
    messageId,
    change: payload,
  })
}

export async function retryAgentInput(
  connectionId: string,
  conversationId: number,
  messageId: string
): Promise<AgentInputItem> {
  return getTransport().call("retry_agent_input", {
    connectionId,
    conversationId,
    messageId,
  })
}

export async function reorderAgentInputs(
  connectionId: string,
  conversationId: number,
  orderedIds: string[]
): Promise<AgentInputItem[]> {
  return getTransport().call("reorder_agent_inputs", {
    connectionId,
    conversationId,
    orderedIds,
  })
}

export async function forceAgentInputsThrough(
  connectionId: string,
  conversationId: number,
  messageId: string,
  expectedPrefixIds: string[]
): Promise<AgentInputItem[]> {
  return getTransport().call("force_agent_inputs_through", {
    connectionId,
    conversationId,
    messageId,
    expectedPrefixIds,
  })
}

export async function resumeAgentInputs(
  connectionId: string,
  conversationId: number
): Promise<void> {
  return getTransport().call("resume_agent_inputs", {
    connectionId,
    conversationId,
  })
}

export async function acpSetMode(
  connectionId: string,
  modeId: string
): Promise<void> {
  return getTransport().call("acp_set_mode", { connectionId, modeId })
}

export async function acpSetConfigOption(
  connectionId: string,
  configId: string,
  valueId: string
): Promise<void> {
  return getTransport().call("acp_set_config_option", {
    connectionId,
    configId,
    valueId,
  })
}

export async function acpCancel(connectionId: string): Promise<void> {
  return getTransport().call("acp_cancel", { connectionId })
}

export async function acpSideQuestion(
  connectionId: string,
  request: import("./side-question").SideQuestionRequest
): Promise<import("./side-question").SideQuestionResult> {
  return getTransport().call(
    "acp_side_question",
    { connectionId, request },
    { timeoutMs: request.action === "ask" ? 210_000 : 20_000 }
  )
}

export interface ForkResult {
  editSendError?: string
  editSendBlocks?: import("./types").PromptInputBlock[]
  forkedSessionId: string
  originalSessionId: string
  siblingConversationId?: number
}

export interface ForkTarget {
  edit?: { turnId: string; originalText: string; text: string }
  sessionId: string
  messageId: string
}

export async function acpFork(request: {
  connectionId: string
  conversationId: number
  folderId: number
  target?: ForkTarget
}): Promise<ForkResult> {
  try {
    const transport = await prepareUiInput(request.conversationId)
    return await transport.call("acp_fork", request)
  } catch (e) {
    // A fork is serialized with prompts on the backend: it returns
    // TurnInProgress while a turn is in flight. Surface it as TurnBusyError so
    // callers can treat it as transient (re-queue) rather than a fork failure.
    if (isTurnInProgressRejection(e)) throw new TurnBusyError()
    throw e
  }
}

export async function acpRespondPermission(
  connectionId: string,
  requestId: string,
  optionId: string
): Promise<void> {
  return getTransport().call("acp_respond_permission", {
    connectionId,
    requestId,
    optionId,
  })
}

/**
 * Submit the user's answer to a blocking `ask_user_question`. Resolves the
 * parked tool call on the backend (and clears the card on every client via the
 * `question_resolved` event). Idempotent: answering an already-resolved /
 * unknown `questionId` is a no-op success.
 */
export async function acpAnswerQuestion(
  connectionId: string,
  questionId: string,
  answer: QuestionAnswer
): Promise<void> {
  return getTransport().call("acp_answer_question", {
    connectionId,
    questionId,
    answer,
  })
}

export async function acpRespondChannelConfirmation(
  connectionId: string,
  confirmationId: string,
  confirmed: boolean
): Promise<void> {
  return getTransport().call("acp_respond_channel_confirmation", {
    connectionId,
    confirmationId,
    confirmed,
  })
}

export type DisconnectSource =
  | "session_disconnect"
  | "view_unmount"
  | "provider_unmount"
  | "preview_replaced"
  | "input_resume_failed"
  | "connect_abandoned"
  | "connect_superseded"
  | "disconnect_all"

export async function acpDisconnect(
  connectionId: string,
  source?: DisconnectSource
): Promise<void> {
  return getTransport().call("acp_disconnect", { connectionId, source })
}

export async function acpDisconnectForReplacement(
  connectionId: string
): Promise<boolean> {
  return getTransport().call("acp_disconnect_for_replacement", { connectionId })
}

export async function acpDisconnectForReplacementDetailed(
  connectionId: string
): Promise<ReplacementResult> {
  return getTransport().call("acp_disconnect_for_replacement_detailed", {
    connectionId,
  })
}

export async function acpTouchConnection(
  connectionId: string,
  options: { visible?: boolean; pendingInput?: boolean } = {}
): Promise<boolean> {
  return getTransport().call("acp_touch_connection", {
    connectionId,
    ...options,
  })
}

export async function acpListConnections(): Promise<ConnectionInfo[]> {
  return getTransport().call("acp_list_connections")
}

export async function acpGetSessionSnapshot(
  connectionId: string
): Promise<LiveSessionSnapshot | null> {
  return getTransport().call("acp_get_session_snapshot", { connectionId })
}

export async function acpGetSessionSnapshotByConversation(
  conversationId: number
): Promise<LiveSessionSnapshot | null> {
  return getTransport().call("acp_get_session_snapshot_by_conversation", {
    conversationId,
  })
}

export async function acpFindConnectionForConversation(
  conversationId: number,
  sessionId: string | undefined,
  agentType: AgentType
): Promise<ConversationConnectionInfo | null> {
  return getTransport().call("acp_find_connection_for_conversation", {
    conversationId,
    sessionId,
    agentType,
  })
}

export async function acpListAgents(): Promise<AcpAgentInfo[]> {
  return getTransport().call("acp_list_agents")
}

const AGENT_VERSION_OPERATION_TIMEOUT_MS = 15 * 60_000

function versionCenterRequest<T extends Record<string, unknown>>(
  request: T
): Record<string, unknown> {
  return isDesktop() && !isRemoteDesktopMode() ? { request } : request
}

export async function agentVersionCenterSnapshot(): Promise<AgentVersionCenterSnapshot> {
  return getTransport().call("agent_version_center_snapshot")
}

export async function refreshAgentVersionCenter(): Promise<AgentVersionCenterSnapshot> {
  return getTransport().call("agent_version_center_refresh")
}

export async function getAgentVersionHistory(
  agentType: AgentType,
  channel?: string | null
): Promise<AgentVersionHistory> {
  return getTransport().call(
    "agent_version_center_agent_history",
    versionCenterRequest({ agentType, channel: channel ?? null })
  )
}

export async function setAgentVersionPin(
  agentType: AgentType,
  version: string | null,
  channel?: string | null
): Promise<void> {
  return getTransport().call(
    "agent_version_center_set_agent_pin",
    versionCenterRequest({ agentType, version, channel: channel ?? null })
  )
}

export async function installAgentVersion(
  agentType: AgentType,
  version: string
): Promise<AgentVersionOperationResult> {
  return getTransport().call(
    "agent_version_center_install_agent",
    versionCenterRequest({ agentType, version }),
    { timeoutMs: AGENT_VERSION_OPERATION_TIMEOUT_MS }
  )
}

export async function switchAgentVersion(
  agentType: AgentType,
  version: string
): Promise<AgentVersionOperationResult> {
  return getTransport().call(
    "agent_version_center_switch_agent",
    versionCenterRequest({ agentType, version })
  )
}

export async function rollbackAgentVersion(
  agentType: AgentType
): Promise<AgentVersionOperationResult> {
  return getTransport().call(
    "agent_version_center_rollback_agent",
    versionCenterRequest({ agentType })
  )
}

export async function getAgentStorageStatus(): Promise<AgentStorageStatus> {
  return getTransport().call("get_agent_storage_status")
}

export async function initializeAgentStorage(params: {
  root: string
  allowSystemDrive?: boolean
  importExistingSettings?: boolean
}): Promise<AgentStorageStatus> {
  return getTransport().call("initialize_agent_storage", {
    root: params.root,
    allowSystemDrive: params.allowSystemDrive ?? false,
    importExistingSettings: params.importExistingSettings ?? true,
  })
}

export async function validateAgentStorageRoot(
  root: string
): Promise<AgentStorageRootValidation> {
  return getTransport().call("validate_agent_storage_root", { root })
}

export async function updateAgentProfileOverride(params: {
  agentType: AgentType
  path: string | null
  allowSystemDrive?: boolean
  allowUserGlobalProfile?: boolean
}): Promise<AgentStorageStatus> {
  return getTransport().call("update_agent_profile_override", {
    agentType: params.agentType,
    path: params.path,
    allowSystemDrive: params.allowSystemDrive ?? false,
    allowUserGlobalProfile: params.allowUserGlobalProfile ?? false,
  })
}

export async function migrateAgentStorage(params: {
  root: string
  allowSystemDrive?: boolean
}): Promise<AgentStorageStatus> {
  return getTransport().call("migrate_agent_storage", {
    root: params.root,
    allowSystemDrive: params.allowSystemDrive ?? false,
  })
}

export async function acpGetAgentStatus(
  agentType: AgentType
): Promise<AcpAgentStatus> {
  return getTransport().call("acp_get_agent_status", { agentType })
}

export async function acpClearBinaryCache(agentType: AgentType): Promise<void> {
  return getTransport().call("acp_clear_binary_cache", { agentType })
}

export async function acpDownloadAgentBinary(
  agentType: AgentType,
  taskId: string,
  version?: string | null
): Promise<void> {
  return getTransport().call("acp_download_agent_binary", {
    agentType,
    version: version ?? null,
    taskId,
  })
}

export async function acpInstallUvTool(taskId: string): Promise<void> {
  // uv install downloads + extracts the toolchain from GitHub; allow well
  // beyond the default 60s web-call timeout so slow networks don't surface a
  // spurious timeout while the backend is still streaming progress.
  return getTransport().call(
    "acp_install_uv_tool",
    { taskId },
    { timeoutMs: 600_000 }
  )
}

export async function acpDetectAgentLocalVersion(
  agentType: AgentType
): Promise<string | null> {
  return getTransport().call("acp_detect_agent_local_version", { agentType })
}

export async function acpPrepareNpxAgent(
  agentType: AgentType,
  registryVersion: string | null | undefined,
  taskId: string,
  cleanFirst: boolean = false,
  version?: string | null
): Promise<string> {
  return getTransport().call("acp_prepare_npx_agent", {
    agentType,
    registryVersion: registryVersion ?? null,
    version: version ?? null,
    cleanFirst,
    taskId,
  })
}

export async function acpUninstallAgent(
  agentType: AgentType,
  taskId: string
): Promise<void> {
  return getTransport().call("acp_uninstall_agent", { agentType, taskId })
}

export async function acpUpdateAgentPreferences(
  agentType: AgentType,
  params: {
    enabled: boolean
    env: Record<string, string>
    config_json?: string | null
    opencode_auth_json?: string | null
    codex_auth_json?: string | null
    codex_config_toml?: string | null
  }
): Promise<number> {
  return getTransport().call("acp_update_agent_preferences", {
    agentType,
    enabled: params.enabled,
    env: params.env,
    configJson: params.config_json ?? null,
    opencodeAuthJson: params.opencode_auth_json ?? null,
    codexAuthJson: params.codex_auth_json ?? null,
    codexConfigToml: params.codex_config_toml ?? null,
  })
}

/** Returns the number of running sessions left on stale config by this save
 *  (for the settings-side "N sessions need restart" toast). */
export async function acpUpdateAgentEnv(
  agentType: AgentType,
  params: {
    enabled: boolean
    env: Record<string, string>
    modelProviderId?: number | null
  }
): Promise<number> {
  return getTransport().call("acp_update_agent_env", {
    agentType,
    enabled: params.enabled,
    env: params.env,
    modelProviderId: params.modelProviderId ?? null,
  })
}

/** Returns the number of running sessions left on stale config by this save
 *  (for the settings-side "N sessions need restart" toast). */
export async function acpUpdateAgentConfig(
  agentType: AgentType,
  params: {
    config_json?: string | null
    opencode_auth_json?: string | null
    codex_auth_json?: string | null
    codex_config_toml?: string | null
  }
): Promise<number> {
  return getTransport().call("acp_update_agent_config", {
    agentType,
    configJson: params.config_json ?? null,
    opencodeAuthJson: params.opencode_auth_json ?? null,
    codexAuthJson: params.codex_auth_json ?? null,
    codexConfigToml: params.codex_config_toml ?? null,
  })
}

/**
 * Persist a Hermes config update. Writes the active provider's API key to
 * ~/.hermes/.env and the model/provider/base_url to ~/.hermes/config.yaml.
 * When `rawConfigYaml` is given, config.yaml is written verbatim (advanced
 * mode), bypassing the structured merge.
 */
export async function acpUpdateHermesConfig(params: {
  provider: string
  apiKey?: string | null
  model?: string | null
  baseUrl?: string | null
  rawConfigYaml?: string | null
}): Promise<void> {
  return getTransport().call("acp_update_hermes_config", {
    provider: params.provider,
    apiKey: params.apiKey ?? null,
    model: params.model ?? null,
    baseUrl: params.baseUrl ?? null,
    rawConfigYaml: params.rawConfigYaml ?? null,
  })
}

/**
 * Persist a Kimi Code config update, keeping exactly one source authoritative.
 * `mode` "apikey" writes the iyw-claw-managed ~/.kimi-code/config.toml provider/model
 * block AND seeds a synthetic gate token so the API key authenticates `kimi acp`
 * (its session gate only checks for a stored token); "login" clears the managed
 * block + removes our synthetic token so a real OAuth login governs; "raw" writes
 * a verbatim config.toml then seeds the gate token. Returns the number of running
 * Kimi sessions left on stale config.
 */
export async function acpUpdateKimiCodeConfig(params: {
  mode: "apikey" | "login" | "raw"
  interfaceType?: string | null
  authType?: string | null
  baseUrl?: string | null
  apiKey?: string | null
  model?: string | null
  maxContextSize?: number | null
  vertexProject?: string | null
  vertexLocation?: string | null
  rawConfigToml?: string | null
}): Promise<number> {
  return getTransport().call("acp_update_kimi_code_config", {
    mode: params.mode,
    interfaceType: params.interfaceType ?? null,
    authType: params.authType ?? null,
    baseUrl: params.baseUrl ?? null,
    apiKey: params.apiKey ?? null,
    model: params.model ?? null,
    maxContextSize: params.maxContextSize ?? null,
    vertexProject: params.vertexProject ?? null,
    vertexLocation: params.vertexLocation ?? null,
    rawConfigToml: params.rawConfigToml ?? null,
  })
}

/**
 * List the models an API key + endpoint can access (GET `<baseUrl>/models`).
 * Validates the key and powers the Kimi settings model picker; throws with the
 * provider's error message on failure.
 */
export async function acpFetchKimiModels(params: {
  baseUrl: string
  apiKey: string
}): Promise<string[]> {
  return getTransport().call("acp_fetch_kimi_models", {
    baseUrl: params.baseUrl,
    apiKey: params.apiKey,
  })
}

/**
 * Apply a structured Pi config update. Merge-writes pi's native
 * `~/.pi/agent/settings.json` (`defaultProvider` / `defaultModel` /
 * `defaultThinkingLevel`) and, when an API key is supplied,
 * `~/.pi/agent/auth.json` (`{ "<provider>": { "type": "api_key", "key": ... } }`),
 * preserving every other key in both files.
 */
export async function acpUpdatePiConfig(params: {
  provider: string
  model: string
  thinkingLevel?: string
  apiKey?: string
  /** Custom/self-hosted provider endpoint. When set, `provider` is written to
   * `models.json` (with `customApi` as the wire protocol). Omit for built-ins. */
  customBaseUrl?: string
  customApi?: string
}): Promise<void> {
  return getTransport().call("acp_update_pi_config", {
    provider: params.provider,
    model: params.model,
    thinkingLevel: params.thinkingLevel ?? null,
    apiKey: params.apiKey ?? null,
    customBaseUrl: params.customBaseUrl ?? null,
    customApi: params.customApi ?? null,
  })
}

/**
 * Read pi's current native config for the settings panel: the three
 * `settings.json` model keys plus the provider names present in `auth.json`
 * (sorted). Missing files surface as `null` / an empty list.
 */
export async function loadPiConfig(): Promise<{
  defaultProvider: string | null
  defaultModel: string | null
  defaultThinkingLevel: string | null
  authProviders: string[]
  /** Custom/self-hosted providers defined in `models.json`, sorted by id. Used
   * to rehydrate the custom-provider form and detect a custom `defaultProvider`. */
  customProviders: { id: string; baseUrl: string; api: string }[]
}> {
  return getTransport().call("acp_load_pi_config", {})
}

/**
 * Legacy diagnostic for validating a Pi command. Managed launches never call
 * this path and always inject the private Pi command from Agent storage.
 */
export async function acpValidatePiCommand(command: string): Promise<{
  found: boolean
  resolvedPath: string | null
  version: string | null
}> {
  return getTransport().call("acp_validate_pi_command", { command })
}

/**
 * Install the private Pi adapter and child command into their shared managed
 * npm prefix. Progress streams on the shared `app://agent-install` topic.
 */
export async function acpInstallPiBinary(taskId: string): Promise<void> {
  return getTransport().call(
    "acp_install_pi_binary",
    { taskId },
    { timeoutMs: 600_000 }
  )
}

/** Uninstall the coupled private Pi runtime. */
export async function acpUninstallPiBinary(taskId: string): Promise<void> {
  return getTransport().call("acp_uninstall_pi_binary", { taskId })
}

/**
 * Launch Hermes's interactive setup in the OS terminal (desktop only). `kind`
 * picks the flow; the backend constructs the exact command from the registry
 * recipe (no arbitrary shell text crosses the boundary).
 */
export async function acpOpenHermesSetupTerminal(
  kind: "setup" | "model"
): Promise<void> {
  return getTransport().call("acp_open_hermes_setup_terminal", { kind })
}

/** Ensure ~/.hermes exists and reveal it in the system file manager (desktop). */
export async function acpRevealHermesHome(): Promise<void> {
  return getTransport().call("acp_reveal_hermes_home", {})
}

export async function acpReorderAgents(agentTypes: AgentType[]): Promise<void> {
  return getTransport().call("acp_reorder_agents", { agentTypes })
}

export async function codexRequestDeviceCode(): Promise<{
  userCode: string
  verificationUrl: string
  deviceAuthId: string
  interval: number
}> {
  return getTransport().call("codex_request_device_code", {})
}

export async function codexPollDeviceCode(params: {
  deviceAuthId: string
  userCode: string
}): Promise<{
  status: "pending" | "success" | "error"
  message?: string
  idToken?: string
  accessToken?: string
  refreshToken?: string
  accountId?: string
}> {
  return getTransport().call("codex_poll_device_code", {
    deviceAuthId: params.deviceAuthId,
    userCode: params.userCode,
  })
}

export async function acpPreflight(
  agentType: AgentType,
  forceRefresh?: boolean
): Promise<PreflightResult> {
  return getTransport().call("acp_preflight", {
    agentType,
    forceRefresh: forceRefresh ?? null,
  })
}

export async function opencodeListPlugins(): Promise<PluginCheckSummary> {
  return getTransport().call("opencode_list_plugins", {})
}

export async function opencodeProviderCatalog(
  forceRefresh?: boolean
): Promise<OpenCodeCatalogProvider[]> {
  return getTransport().call("opencode_provider_catalog", {
    forceRefresh: forceRefresh ?? null,
  })
}

export async function opencodeInstallPlugins(
  taskId: string,
  names?: string[] | null
): Promise<void> {
  return getTransport().call("opencode_install_plugins", {
    names: names ?? null,
    taskId,
  })
}

export async function opencodeUninstallPlugin(
  name: string
): Promise<PluginCheckSummary> {
  return getTransport().call("opencode_uninstall_plugin", { name })
}

export async function acpListAgentSkills(params: {
  agentType: AgentType
  workspacePath?: string | null
  includeDisabled?: boolean | null
}): Promise<AgentSkillsListResult> {
  return getTransport().call("acp_list_agent_skills", {
    agentType: params.agentType,
    workspacePath: params.workspacePath ?? null,
    includeDisabled: params.includeDisabled ?? null,
  })
}

export async function acpReadAgentSkill(params: {
  agentType: AgentType
  scope: AgentSkillScope
  skillId: string
  workspacePath?: string | null
}): Promise<AgentSkillContent> {
  return getTransport().call("acp_read_agent_skill", {
    agentType: params.agentType,
    scope: params.scope,
    skillId: params.skillId,
    workspacePath: params.workspacePath ?? null,
  })
}

export async function acpTakeOverAgentSkill(params: {
  agentType: AgentType
  skillId: string
  syncMode?: AgentSkillSyncMode | null
}): Promise<AgentSkillItem> {
  return getTransport().call("acp_take_over_agent_skill", {
    agentType: params.agentType,
    skillId: params.skillId,
    syncMode: params.syncMode ?? null,
  })
}

export async function acpSaveAgentSkill(params: {
  agentType: AgentType
  scope: AgentSkillScope
  skillId: string
  content: string
  files?: AgentSkillFile[] | null
  workspacePath?: string | null
  layout?: AgentSkillLayout | null
  syncMode?: AgentSkillSyncMode | null
  official?: boolean | null
}): Promise<AgentSkillItem> {
  return getTransport().call("acp_save_agent_skill", {
    agentType: params.agentType,
    scope: params.scope,
    skillId: params.skillId,
    content: params.content,
    files: params.files ?? null,
    workspacePath: params.workspacePath ?? null,
    layout: params.layout ?? null,
    syncMode: params.syncMode ?? null,
    official: params.official ?? null,
  })
}

export async function acpSetAgentSkillEnabled(params: {
  agentType: AgentType
  scope: AgentSkillScope
  skillId: string
  workspacePath?: string | null
  enabled: boolean
  syncMode?: AgentSkillSyncMode | null
}): Promise<AgentSkillItem> {
  return getTransport().call("acp_set_agent_skill_enabled", {
    agentType: params.agentType,
    scope: params.scope,
    skillId: params.skillId,
    workspacePath: params.workspacePath ?? null,
    enabled: params.enabled,
    syncMode: params.syncMode ?? null,
  })
}

export async function skillInventoryList(
  workspacePath?: string | null
): Promise<SkillInventorySnapshot> {
  return getTransport().call("skill_inventory_list", {
    workspacePath: workspacePath ?? null,
  })
}

export async function skillActivationSet(
  request: SkillActivationSetRequest
): Promise<SkillActivationSetResult> {
  return getTransport().call("skill_activation_set", {
    request: {
      ...request,
      workspacePath: request.workspacePath ?? null,
      syncMode: request.syncMode ?? null,
      expectedRevision: request.expectedRevision ?? null,
    },
  })
}

export async function skillTakeOver(
  request: SkillTakeOverRequest
): Promise<SkillMutationResult> {
  return getTransport().call("skill_take_over", {
    request: {
      ...request,
      workspacePath: request.workspacePath ?? null,
      syncMode: request.syncMode ?? null,
      expectedRevision: request.expectedRevision ?? null,
    },
  })
}

export async function skillReconcile(
  request: SkillReconcileRequest
): Promise<SkillMutationResult> {
  return getTransport().call("skill_reconcile", {
    request: {
      workspacePath: request.workspacePath ?? null,
      agentType: request.agentType ?? null,
    },
  })
}

export async function acpDeleteAgentSkill(params: {
  agentType: AgentType
  scope: AgentSkillScope
  skillId: string
  workspacePath?: string | null
}): Promise<void> {
  return getTransport().call("acp_delete_agent_skill", {
    agentType: params.agentType,
    scope: params.scope,
    skillId: params.skillId,
    workspacePath: params.workspacePath ?? null,
  })
}

export async function managedSkillsGetGlobalState(): Promise<ManagedSkillGlobalState> {
  return getTransport().call("managed_skills_get_global_state")
}

export async function managedSkillsGetFamilyState(
  family: ManagedSkillFamily
): Promise<ManagedSkillFamilyState> {
  return getTransport().call("managed_skills_get_family_state", { family })
}

export async function managedSkillsSetGlobalEnabled(
  family: ManagedSkillFamily,
  enabled: boolean
): Promise<ManagedSkillSyncReport> {
  return getTransport().call(
    "managed_skills_set_global_enabled",
    {
      family,
      enabled,
    },
    family === "computer_use" && enabled ? { timeoutMs: 630_000 } : undefined
  )
}

export async function managedSkillsSetSkillEnabled(
  family: ManagedSkillFamily,
  skillId: string,
  enabled: boolean
): Promise<ManagedSkillSyncReport> {
  return getTransport().call(
    "managed_skills_set_skill_enabled",
    {
      family,
      skillId,
      enabled,
    },
    family === "computer_use" && enabled ? { timeoutMs: 630_000 } : undefined
  )
}

export async function managedSkillsReconcileFamily(
  family: ManagedSkillFamily
): Promise<ManagedSkillSyncReport> {
  return getTransport().call("managed_skills_reconcile_family", { family })
}

// ─── Experts (built-in expert skills) ───────────────────────────────────

export async function expertsList(): Promise<ExpertListItem[]> {
  return getTransport().call("experts_list")
}

export async function expertsGetInstallStatus(
  expertId: string
): Promise<ExpertInstallStatus[]> {
  return getTransport().call("experts_get_install_status", { expertId })
}

/** One round-trip snapshot of every (expert, agent) link state for the matrix. */
export async function expertsListAllInstallStatuses(): Promise<
  ExpertInstallStatus[]
> {
  return getTransport().call("experts_list_all_install_statuses")
}

/** Apply a batch of enable/disable ops; returns one result per op. */
export async function expertsApplyLinks(
  ops: LinkOp[]
): Promise<LinkOpResult[]> {
  return getTransport().call("experts_apply_links", { ops })
}

export async function expertsLinkToAgent(params: {
  expertId: string
  agentType: AgentType
}): Promise<ExpertInstallStatus> {
  return getTransport().call("experts_link_to_agent", {
    expertId: params.expertId,
    agentType: params.agentType,
  })
}

export async function expertsUnlinkFromAgent(params: {
  expertId: string
  agentType: AgentType
}): Promise<void> {
  return getTransport().call("experts_unlink_from_agent", {
    expertId: params.expertId,
    agentType: params.agentType,
  })
}

export async function expertsReadContent(expertId: string): Promise<string> {
  return getTransport().call("experts_read_content", { expertId })
}

export async function expertsOpenCentralDir(): Promise<string> {
  return getTransport().call("experts_open_central_dir")
}

// ─── Internet tools ───

export async function internetToolsDetect(): Promise<InternetToolInfo[]> {
  return getTransport().call("internet_tools_detect")
}

export async function internetToolInstall(
  tool: InternetToolId
): Promise<InternetToolInfo> {
  return getTransport().call(
    "internet_tool_install",
    { tool },
    { timeoutMs: 630_000 }
  )
}

export async function internetToolUninstall(
  tool: InternetToolId,
  removeConfig = false
): Promise<InternetToolInfo> {
  return getTransport().call("internet_tool_uninstall", {
    tool,
    removeConfig,
  })
}

export async function internetToolsSyncSkills(): Promise<InternetSkillSyncReport> {
  return getTransport().call("internet_tools_sync_skills")
}

export async function internetToolsListSkills(): Promise<InternetToolSkill[]> {
  return getTransport().call("internet_tools_list_skills")
}

export async function internetToolsReadSkill(skillId: string): Promise<string> {
  return getTransport().call("internet_tools_read_skill", { skillId })
}

export async function internetToolsAgentReachDoctor(): Promise<
  InternetChannelStatus[]
> {
  return getTransport().call("internet_tools_agent_reach_doctor", undefined, {
    timeoutMs: 120_000,
  })
}

export async function internetToolsOpencliDoctor(): Promise<OpencliDoctorResult> {
  return getTransport().call("internet_tools_opencli_doctor", undefined, {
    timeoutMs: 90_000,
  })
}

export async function internetToolsConfigureAgentReach(
  key: AgentReachConfigKey,
  value: string
): Promise<void> {
  return getTransport().call("internet_tools_configure_agent_reach", {
    key,
    value,
  })
}

export async function internetToolsImportBrowser(
  browser: SupportedBrowser
): Promise<void> {
  return getTransport().call(
    "internet_tools_import_browser",
    { browser },
    { timeoutMs: 150_000 }
  )
}

export async function internetToolsInstallChannels(
  channels: AgentReachChannel[]
): Promise<InternetChannelStatus[]> {
  return getTransport().call(
    "internet_tools_install_channels",
    { channels },
    { timeoutMs: 630_000 }
  )
}

// ─── Office tools ───

export async function officecliDetect(): Promise<OfficecliInfo> {
  return getTransport().call("officecli_detect")
}

export async function officecliBootstrap(
  taskId: string
): Promise<SkillSyncReport> {
  return getTransport().call(
    "officecli_bootstrap",
    { taskId },
    // Includes the installer's 600s backend deadline plus the full skill sync.
    { timeoutMs: 900_000 }
  )
}

// ─── Managed runtime bootstrap ───

export async function runtimeBootstrap(
  taskId: string
): Promise<RuntimeBootstrapReport> {
  // Two archives at up to 600s of download budget each, plus extraction;
  // progress streams separately via `app://runtime-bootstrap` events.
  return getTransport().call(
    "runtime_bootstrap",
    { taskId },
    { timeoutMs: 1_500_000 }
  )
}

export async function bootstrapInitStatus(): Promise<BootstrapInitStatusReport> {
  return getTransport().call("bootstrap_init_status", {})
}

export async function bootstrapInitialize(params: {
  channel?: string
  repair?: boolean
  taskId: string
}): Promise<BootstrapInitStatusReport> {
  return getTransport().call(
    "bootstrap_initialize",
    {
      channel: params.channel ?? "stable",
      repair: params.repair ?? false,
      taskId: params.taskId,
    },
    { timeoutMs: 1_800_000 }
  )
}
export async function officecliInstall(taskId: string): Promise<OfficecliInfo> {
  // The vendor installer downloads + extracts a multi-MB binary; allow well
  // beyond the default 60s web-call timeout so slow networks don't surface a
  // spurious timeout while progress is still streaming. Sits 30s ABOVE the
  // backend's own 600s deadline so the backend's structured timeout error wins
  // the race instead of a generic transport abort. `taskId` correlates the
  // `app://officecli-install` stream the settings page subscribes to.
  return getTransport().call(
    "officecli_install",
    { taskId },
    { timeoutMs: 630_000 }
  )
}

export async function officecliUninstall(): Promise<OfficecliInfo> {
  return getTransport().call("officecli_uninstall")
}

export async function officecliListSkills(): Promise<OfficecliSkill[]> {
  return getTransport().call("officecli_list_skills")
}

export async function officecliSyncSkills(): Promise<SkillSyncReport> {
  return getTransport().call("officecli_sync_skills")
}

export async function officecliSkillLinkToAgent(params: {
  skillId: string
  agentType: AgentType
}): Promise<ExpertInstallStatus> {
  return getTransport().call("officecli_skill_link_to_agent", params)
}

export async function officecliSkillUnlinkFromAgent(params: {
  skillId: string
  agentType: AgentType
}): Promise<void> {
  return getTransport().call("officecli_skill_unlink_from_agent", params)
}

export async function officecliSkillGetInstallStatus(
  skillId: string
): Promise<ExpertInstallStatus[]> {
  return getTransport().call("officecli_skill_get_install_status", { skillId })
}

/** One round-trip snapshot of every (skill, agent) link state for the matrix. */
export async function officecliSkillListAllInstallStatuses(): Promise<
  ExpertInstallStatus[]
> {
  return getTransport().call("officecli_skill_list_all_install_statuses")
}

/** Apply a batch of enable/disable ops; returns one result per op. */
export async function officecliSkillApplyLinks(
  ops: LinkOp[]
): Promise<LinkOpResult[]> {
  return getTransport().call("officecli_skill_apply_links", { ops })
}

export async function officecliSkillReadContent(
  skillId: string
): Promise<string> {
  return getTransport().call("officecli_skill_read_content", { skillId })
}

/**
 * Render an office file (.docx/.xlsx/.pptx) to self-contained HTML via the
 * OfficeCLI backend, for the in-app preview. `path` is relative to `rootPath`.
 */
export async function officecliRenderHtml(
  rootPath: string,
  path: string
): Promise<string> {
  return getTransport().call("officecli_render_html", { rootPath, path })
}

/**
 * Start (or share, by ref-count) a long-lived `officecli watch` preview server
 * for an office file and return its loopback `port` plus a per-watch `cap`
 * capability. `path` is relative to `rootPath`. Live refresh is driven by
 * officecli's own SSE channel, so the preview no longer re-reads (and locks)
 * the file the way the one-shot {@link officecliRenderHtml} did.
 *
 * `cap` is only used by web/server mode, where the iframe loads the preview
 * through the `/api/office-watch-proxy/{port}` reverse proxy and authenticates
 * with `?cap=` (the master token never enters the iframe). Desktop ignores it.
 */
export async function startOfficeWatch(
  rootPath: string,
  path: string
): Promise<{ port: number; cap: string }> {
  return getTransport().call("start_office_watch", { rootPath, path })
}

/** Release one reference to an office file's watch preview server. */
export async function stopOfficeWatch(
  rootPath: string,
  path: string
): Promise<void> {
  return getTransport().call("stop_office_watch", { rootPath, path })
}

export async function getSystemProxySettings(): Promise<SystemProxySettings> {
  return getTransport().call("get_system_proxy_settings")
}

export async function updateSystemProxySettings(
  settings: SystemProxySettings
): Promise<SystemProxySettings> {
  return getTransport().call("update_system_proxy_settings", { settings })
}

export async function getSystemLanguageSettings(): Promise<SystemLanguageSettings> {
  return getTransport().call("get_system_language_settings")
}

export async function updateSystemLanguageSettings(
  settings: SystemLanguageSettings
): Promise<SystemLanguageSettings> {
  return getTransport().call("update_system_language_settings", { settings })
}

export async function getSystemRenderingSettings(): Promise<SystemRenderingSettings> {
  return getTransport().call("get_system_rendering_settings")
}

export async function updateSystemRenderingSettings(
  settings: SystemRenderingSettings
): Promise<SystemRenderingSettings> {
  return getTransport().call("update_system_rendering_settings", { settings })
}

export async function getSkillAutoUpdateSettings(): Promise<SkillAutoUpdateSettings> {
  return getTransport().call("get_skill_auto_update_settings")
}

export async function updateSkillAutoUpdateSettings(
  settings: SkillAutoUpdateSettings
): Promise<SkillAutoUpdateSettings> {
  return getTransport().call("update_skill_auto_update_settings", { settings })
}

// --- Logging ---

/** Live-tail channel: one event per appended log record. */
export const LOG_APPENDED_EVENT = "logs://appended"
/** Cross-window broadcast announcing a log-level change. */
export const LOG_SETTINGS_CHANGED_EVENT = "log-settings://changed"

export async function getLogSettings(): Promise<LogSettingsView> {
  return getTransport().call("get_log_settings")
}

export async function setLogSettings(
  settings: LogSettings
): Promise<LogSettings> {
  return getTransport().call("set_log_settings", { settings })
}

export async function getRecentLogs(params: {
  limit: number
  minLevel?: string
  search?: string
}): Promise<LogRecord[]> {
  return getTransport().call("get_recent_logs", {
    limit: params.limit,
    minLevel: params.minLevel,
    search: params.search,
  })
}

export async function listLogFiles(): Promise<LogFileInfo[]> {
  return getTransport().call("list_log_files")
}

/** Ensure the logs dir exists and open it in the system file manager. */
export async function openLogsDir(): Promise<void> {
  return getTransport().call("open_logs_dir")
}

/** Read a single on-disk log file (web download / paginate). Returns the
 * newest `maxBytes` when capped. */
export async function readLogFile(
  name: string,
  maxBytes?: number
): Promise<string> {
  return getTransport().call("read_log_file", { name, maxBytes })
}

export async function subscribeLogAppended(
  handler: (record: LogRecord) => void
): Promise<() => void> {
  return getTransport().subscribe<LogRecord>(LOG_APPENDED_EVENT, handler)
}

export async function subscribeLogSettingsChanged(
  handler: (settings: LogSettings) => void
): Promise<() => void> {
  return getTransport().subscribe<LogSettings>(
    LOG_SETTINGS_CHANGED_EVENT,
    handler
  )
}

// --- Version Control ---

export async function detectGit(): Promise<GitDetectResult> {
  return getTransport().call("detect_git")
}

export async function testGitPath(path: string): Promise<GitDetectResult> {
  return getTransport().call("test_git_path", { path })
}

export async function getGitSettings(): Promise<GitSettings> {
  return getTransport().call("get_git_settings")
}

export async function updateGitSettings(
  settings: GitSettings
): Promise<GitSettings> {
  return getTransport().call("update_git_settings", { settings })
}

export async function getGitHubAccounts(): Promise<GitHubAccountsSettings> {
  return getTransport().call("get_github_accounts")
}

export async function validateGitHubToken(
  serverUrl: string,
  token: string
): Promise<GitHubTokenValidation> {
  return getTransport().call("validate_github_token", { serverUrl, token })
}

export async function updateGitHubAccounts(
  settings: GitHubAccountsSettings
): Promise<GitHubAccountsSettings> {
  return getTransport().call("update_github_accounts", { settings })
}

export async function saveAccountToken(
  accountId: string,
  token: string
): Promise<void> {
  return getTransport().call("save_account_token", { accountId, token })
}

export async function getAccountToken(
  accountId: string
): Promise<string | null> {
  return getTransport().call("get_account_token", { accountId })
}

export async function deleteAccountToken(accountId: string): Promise<void> {
  return getTransport().call("delete_account_token", { accountId })
}

export async function mcpScanLocal(): Promise<LocalMcpServer[]> {
  return getTransport().call("mcp_scan_local")
}

export async function mcpListMarketplaces(): Promise<McpMarketplaceProvider[]> {
  return getTransport().call("mcp_list_marketplaces")
}

export async function mcpSearchMarketplace(params: {
  providerId: string
  query?: string | null
  limit?: number | null
  offset?: number | null
}): Promise<McpMarketplaceItem[]> {
  return getTransport().call("mcp_search_marketplace", {
    providerId: params.providerId,
    query: params.query ?? null,
    limit: params.limit ?? null,
    offset: params.offset ?? null,
  })
}

export async function mcpGetMarketplaceServerDetail(params: {
  providerId: string
  serverId: string
}): Promise<McpMarketplaceServerDetail> {
  return getTransport().call("mcp_get_marketplace_server_detail", {
    providerId: params.providerId,
    serverId: params.serverId,
  })
}

export async function mcpInstallFromMarketplace(params: {
  providerId: string
  serverId: string
  specOverride?: Record<string, unknown> | null
  optionId?: string | null
  protocol?: string | null
  parameterValues?: Record<string, unknown> | null
}): Promise<LocalMcpServer> {
  return getTransport().call("mcp_install_from_marketplace", {
    providerId: params.providerId,
    serverId: params.serverId,
    specOverride: params.specOverride ?? null,
    optionId: params.optionId ?? null,
    protocol: params.protocol ?? null,
    parameterValues: params.parameterValues ?? null,
  })
}

export async function mcpUpsertLocalServer(params: {
  serverId: string
  spec: Record<string, unknown>
}): Promise<LocalMcpServer> {
  return getTransport().call("mcp_upsert_local_server", {
    serverId: params.serverId,
    spec: params.spec,
  })
}

export async function mcpSetServerEnabled(
  serverId: string,
  enabled: boolean
): Promise<LocalMcpServer | null> {
  return getTransport().call("mcp_set_server_enabled", { serverId, enabled })
}

export async function mcpSetServerApps(
  serverId: string,
  apps: McpAppType[]
): Promise<LocalMcpServer | null> {
  return getTransport().call("mcp_set_server_apps", { serverId, apps })
}

export async function mcpRemoveServer(
  serverId: string,
  apps?: McpAppType[] | null
): Promise<boolean> {
  return getTransport().call("mcp_remove_server", {
    serverId,
    apps: apps ?? null,
  })
}

// Folder history commands

export async function loadFolderHistory(): Promise<FolderHistoryEntry[]> {
  return getTransport().call("load_folder_history")
}

export async function getFolder(folderId: number): Promise<FolderDetail> {
  return getTransport().call("get_folder", { folderId })
}

export async function listAllConversations(params?: {
  folder_ids?: number[] | null
  agent_type?: AgentType | null
  search?: string | null
  sort_by?: string | null
  status?: string | null
  include_children?: boolean | null
}): Promise<DbConversationSummary[]> {
  return getTransport().call("list_all_conversations", {
    folderIds: params?.folder_ids ?? null,
    agentType: params?.agent_type ?? null,
    search: params?.search ?? null,
    sortBy: params?.sort_by ?? null,
    status: params?.status ?? null,
    includeChildren: params?.include_children ?? null,
  })
}

export async function listChildConversations(
  parentConversationId: number
): Promise<DbConversationSummary[]> {
  return getTransport().call("list_child_conversations", {
    parentConversationId,
  })
}

export async function listOpenedTabs(): Promise<OpenedTabsSnapshot> {
  return getTransport().call("list_opened_tabs")
}

export async function saveOpenedTabs(
  items: OpenedTab[],
  expectedVersion: number,
  origin: string
): Promise<SaveTabsOutcome> {
  return getTransport().call("save_opened_tabs", {
    items,
    expectedVersion,
    origin,
  })
}

export async function listOpenFolderDetails(): Promise<FolderDetail[]> {
  return getTransport().call("list_open_folder_details")
}

export async function listAllFolderDetails(): Promise<FolderDetail[]> {
  return getTransport().call("list_all_folder_details")
}

export async function openFolderById(folderId: number): Promise<FolderDetail> {
  return getTransport().call("open_folder_by_id", { folderId })
}

export async function removeFolderFromWorkspace(
  folderId: number
): Promise<void> {
  return getTransport().call("remove_folder_from_workspace", { folderId })
}

export async function reorderFolders(ids: number[]): Promise<void> {
  return getTransport().call("reorder_folders", { ids })
}

export async function updateFolderColor(
  folderId: number,
  color: FolderThemeColor
): Promise<FolderDetail> {
  return getTransport().call("update_folder_color", { folderId, color })
}

export async function updateFolderDefaultAgent(
  folderId: number,
  defaultAgentType: AgentType | null
): Promise<FolderDetail> {
  return getTransport().call("update_folder_default_agent", {
    folderId,
    defaultAgentType,
  })
}

export async function importLocalConversations(
  folderId: number
): Promise<ImportResult> {
  return getTransport().call("import_local_conversations", { folderId })
}

export async function getFolderConversation(
  conversationId: number,
  before?: number,
  forceRefresh: boolean = false
): Promise<DbConversationDetail> {
  return requestConversationHistory(getTransport(), {
    conversationId,
    before,
    forceRefresh,
  })
}

export function getConversationVerifications(conversationId: number) {
  return getTransport().call<import("./side-question").SideQuestionEntry[]>(
    "get_conversation_verifications",
    { conversationId }
  )
}

export async function getConversationContextPrimer(
  conversationId: number
): Promise<ConversationContextPrimer> {
  return getTransport().call("get_conversation_context_primer", {
    conversationId,
  })
}

export async function getConversationContinuationPrimer(
  conversationId: number
): Promise<ConversationContextPrimer> {
  return getTransport().call("get_conversation_continuation_primer", {
    conversationId,
  })
}

export async function removeFolderFromHistory(path: string): Promise<void> {
  return getTransport().call("remove_folder_from_history", { path })
}

export async function createFolderDirectory(path: string): Promise<void> {
  return getTransport().call("create_folder_directory", { path })
}

export async function getGitBranch(path: string): Promise<string | null> {
  return getTransport().call("get_git_branch", { path })
}

export async function getGitHead(path: string): Promise<GitHeadInfo> {
  return getTransport().call("get_git_head", { path })
}

export async function gitInit(path: string): Promise<void> {
  return getTransport().call("git_init", { path })
}

export async function gitPull(
  path: string,
  credentials?: GitCredentials | null
): Promise<GitPullResult> {
  return getTransport().call("git_pull", {
    path,
    credentials: credentials ?? null,
  })
}

export async function gitStartPullMerge(
  path: string,
  upstreamCommit?: string | null
): Promise<void> {
  return getTransport().call("git_start_pull_merge", { path, upstreamCommit })
}

export async function gitHasMergeHead(path: string): Promise<boolean> {
  return getTransport().call("git_has_merge_head", { path })
}

export async function gitFetch(
  path: string,
  credentials?: GitCredentials | null
): Promise<string> {
  return getTransport().call("git_fetch", {
    path,
    credentials: credentials ?? null,
  })
}

export async function gitPushInfo(path: string): Promise<GitPushInfo> {
  return getTransport().call("git_push_info", { path })
}

export async function gitPush(
  path: string,
  remote?: string | null,
  credentials?: GitCredentials | null,
  folderId?: number | null
): Promise<GitPushResult> {
  return getTransport().call("git_push", {
    path,
    remote: remote ?? null,
    credentials: credentials ?? null,
    folderId: folderId ?? null,
  })
}

export async function gitNewBranch(
  path: string,
  branchName: string,
  startPoint?: string
): Promise<void> {
  return getTransport().call("git_new_branch", {
    path,
    branchName,
    startPoint: startPoint ?? null,
  })
}

export async function gitWorktreeAdd(
  path: string,
  branchName: string,
  worktreePath: string
): Promise<void> {
  return getTransport().call("git_worktree_add", {
    path,
    branchName,
    worktreePath,
  })
}

export async function gitCheckout(
  path: string,
  branchName: string
): Promise<void> {
  return getTransport().call("git_checkout", { path, branchName })
}

export async function gitListBranches(path: string): Promise<string[]> {
  return getTransport().call("git_list_branches", { path })
}

export async function gitListAllBranches(path: string): Promise<GitBranchList> {
  return getTransport().call("git_list_all_branches", { path })
}

export async function gitMerge(
  path: string,
  branchName: string
): Promise<GitMergeResult> {
  return getTransport().call("git_merge", { path, branchName })
}

export async function gitRebase(
  path: string,
  branchName: string
): Promise<GitRebaseResult> {
  return getTransport().call("git_rebase", { path, branchName })
}

export async function gitDeleteBranch(
  path: string,
  branchName: string,
  force: boolean = false
): Promise<string> {
  return getTransport().call("git_delete_branch", {
    path,
    branchName,
    force,
  })
}

export async function gitDeleteRemoteBranch(
  path: string,
  remote: string,
  branch: string,
  credentials?: GitCredentials | null
): Promise<void> {
  return getTransport().call("git_delete_remote_branch", {
    path,
    remote,
    branch,
    credentials: credentials ?? null,
  })
}

export async function gitListConflicts(path: string): Promise<string[]> {
  return getTransport().call("git_list_conflicts", { path })
}

export async function gitConflictFileVersions(
  path: string,
  file: string
): Promise<GitConflictFileVersions> {
  return getTransport().call("git_conflict_file_versions", { path, file })
}

export async function gitResolveConflict(
  path: string,
  file: string,
  content: string
): Promise<void> {
  return getTransport().call("git_resolve_conflict", { path, file, content })
}

export async function gitAbortOperation(
  path: string,
  operation: string
): Promise<void> {
  return getTransport().call("git_abort_operation", { path, operation })
}

export async function gitContinueOperation(
  path: string,
  operation: string
): Promise<void> {
  return getTransport().call("git_continue_operation", { path, operation })
}

export async function openMergeWindow(
  folderId: number,
  operation: string,
  upstreamCommit?: string | null
): Promise<void> {
  const locale = getCurrentEffectiveAppLocale()
  if (isDesktop()) {
    return getShellTransport().call("open_merge_window", {
      folderId,
      operation,
      upstreamCommit: upstreamCommit ?? null,
      locale,
      remoteConnectionId: getActiveRemoteConnectionId(),
    })
  }
  const result = await getTransport().call<{ path: string }>(
    "open_merge_window",
    {
      folderId,
      operation,
      upstreamCommit: upstreamCommit ?? null,
      locale,
    }
  )
  window.open(result.path, `merge-${folderId}`)
}

export async function openStashWindow(folderId: number): Promise<void> {
  const locale = getCurrentEffectiveAppLocale()
  if (isDesktop()) {
    return getShellTransport().call("open_stash_window", {
      folderId,
      locale,
      remoteConnectionId: getActiveRemoteConnectionId(),
    })
  }
  const result = await getTransport().call<{ path: string }>(
    "open_stash_window",
    { folderId, locale }
  )
  window.open(result.path, `stash-${folderId}`)
}

export async function openPushWindow(folderId: number): Promise<void> {
  const locale = getCurrentEffectiveAppLocale()
  if (isDesktop()) {
    return getShellTransport().call("open_push_window", {
      folderId,
      locale,
      remoteConnectionId: getActiveRemoteConnectionId(),
    })
  }
  const result = await getTransport().call<{ path: string }>(
    "open_push_window",
    { folderId, locale }
  )
  window.open(result.path, `push-${folderId}`)
}

export async function gitStashPush(
  path: string,
  message?: string,
  keepIndex?: boolean
): Promise<string> {
  return getTransport().call("git_stash_push", {
    path,
    message: message ?? null,
    keepIndex: keepIndex ?? false,
  })
}

export async function gitStashPop(
  path: string,
  stashRef?: string
): Promise<string> {
  return getTransport().call("git_stash_pop", {
    path,
    stashRef: stashRef ?? null,
  })
}

export async function gitStashList(path: string): Promise<GitStashEntry[]> {
  return getTransport().call("git_stash_list", { path })
}

export async function gitStashApply(
  path: string,
  stashRef: string
): Promise<string> {
  return getTransport().call("git_stash_apply", { path, stashRef })
}

export async function gitStashDrop(
  path: string,
  stashRef: string
): Promise<string> {
  return getTransport().call("git_stash_drop", { path, stashRef })
}

export async function gitStashClear(path: string): Promise<string> {
  return getTransport().call("git_stash_clear", { path })
}

export async function gitStashShow(
  path: string,
  stashRef: string
): Promise<GitStatusEntry[]> {
  return getTransport().call("git_stash_show", { path, stashRef })
}

export async function gitListRemotes(path: string): Promise<GitRemote[]> {
  return getTransport().call("git_list_remotes", { path })
}

export async function gitFetchRemote(
  path: string,
  name: string,
  credentials?: GitCredentials | null
): Promise<string> {
  return getTransport().call("git_fetch_remote", {
    path,
    name,
    credentials: credentials ?? null,
  })
}

export async function gitAddRemote(
  path: string,
  name: string,
  url: string
): Promise<void> {
  return getTransport().call("git_add_remote", { path, name, url })
}

export async function gitRemoveRemote(
  path: string,
  name: string
): Promise<void> {
  return getTransport().call("git_remove_remote", { path, name })
}

export async function gitSetRemoteUrl(
  path: string,
  name: string,
  url: string
): Promise<void> {
  return getTransport().call("git_set_remote_url", { path, name, url })
}

export async function gitStatus(
  path: string,
  showAllUntracked?: boolean
): Promise<GitStatusEntry[]> {
  return getTransport().call("git_status", {
    path,
    showAllUntracked: showAllUntracked ?? null,
  })
}

export async function gitDiff(path: string, file?: string): Promise<string> {
  return getTransport().call("git_diff", { path, file: file ?? null })
}

export async function gitDiffWithBranch(
  path: string,
  branch: string,
  file?: string
): Promise<string> {
  return getTransport().call("git_diff_with_branch", {
    path,
    branch,
    file: file ?? null,
  })
}

export async function gitShowDiff(
  path: string,
  commit: string,
  file?: string
): Promise<string> {
  return getTransport().call("git_show_diff", {
    path,
    commit,
    file: file ?? null,
  })
}

export async function gitShowFile(
  path: string,
  file: string,
  refName?: string
): Promise<string> {
  return getTransport().call("git_show_file", {
    path,
    file,
    refName: refName ?? null,
  })
}

export async function gitIsTracked(
  path: string,
  file: string
): Promise<boolean> {
  return getTransport().call("git_is_tracked", { path, file })
}

export async function gitCommit(
  path: string,
  message: string,
  files: string[],
  folderId?: number | null
): Promise<GitCommitResult> {
  return getTransport().call("git_commit", {
    path,
    message,
    files,
    folderId: folderId ?? null,
  })
}

export async function gitRollbackFile(
  path: string,
  file: string
): Promise<void> {
  return getTransport().call("git_rollback_file", { path, file })
}

export async function gitAddFiles(
  path: string,
  files: string[]
): Promise<void> {
  return getTransport().call("git_add_files", { path, files })
}

// Window management commands

export async function openFolder(path: string): Promise<FolderDetail> {
  return getTransport().call("open_folder", { path })
}

/**
 * Open a freshly created git worktree directory as a folder, recording the root
 * folder it descends from (`sourceFolderId` is the folder the worktree was
 * created from; the backend flattens to the root). Lets the worktree folder be
 * merged under its parent in the sidebar.
 */
export async function openWorktreeFolder(
  path: string,
  sourceFolderId: number
): Promise<FolderDetail> {
  return getTransport().call("open_worktree_folder", { path, sourceFolderId })
}

/**
 * Resolve where `branch` is checked out across the repo's worktrees. Returns the
 * canonical worktree path (or null if the branch isn't checked out anywhere) and
 * the registered folder id owning that path (or null for an external worktree).
 * Path matching is canonicalized on the host that runs git, so it is correct for
 * symlinked and remote-workspace paths the webview cannot resolve.
 */
export async function resolveWorktreeFolder(
  repoPath: string,
  branch: string
): Promise<WorktreeResolution> {
  return getTransport().call("resolve_worktree_folder", { repoPath, branch })
}

export async function openCommitWindow(folderId: number): Promise<void> {
  const locale = getCurrentEffectiveAppLocale()
  if (isDesktop()) {
    return getShellTransport().call("open_commit_window", {
      folderId,
      locale,
      remoteConnectionId: getActiveRemoteConnectionId(),
    })
  }
  const result = await getTransport().call<{ path: string }>(
    "open_commit_window",
    { folderId, locale }
  )
  window.open(result.path, `commit-${folderId}`)
}

export type { SettingsSection } from "./settings-navigation"

export async function openSettingsWindow(
  section?: SettingsSection,
  options?: OpenSettingsDialogOptions
): Promise<void> {
  if (!brandVisible("settings")) return
  const normalizedSection = normalizeSettingsSection(section)
  if (!isDesktop() && requestSettingsDialog(normalizedSection, options)) return

  const locale = getCurrentEffectiveAppLocale()
  if (isDesktop()) {
    return getShellTransport().call("open_settings_window", {
      section: normalizedSection,
      agentType: options?.agentType ?? null,
      locale,
      remoteConnectionId: getActiveRemoteConnectionId(),
    })
  }
  // Web mode: open in new window
  const result = await getTransport().call<{ path: string }>(
    "open_settings_window",
    {
      section: normalizedSection,
      agentType: options?.agentType ?? null,
      locale,
    }
  )
  window.location.assign(
    result.path || buildSettingsPath(normalizedSection, options)
  )
}

// Conversation CRUD commands

export async function createConversation(
  folderId: number,
  agentType: AgentType,
  title?: string
): Promise<number> {
  return getTransport().call("create_conversation", {
    folderId,
    agentType,
    title: title ?? null,
  })
}

/**
 * Create a folderless "chat mode" conversation. The backend lazily creates a
 * dated per-conversation scratch dir and a dedicated hidden chat folder
 * backing it, then the conversation. Returns the new conversation id plus that
 * folder so the caller can seed `allFolders` (cwd / active-folder) immediately.
 */
export async function createChatConversation(
  agentType: AgentType,
  title?: string,
  // Reuse a scratch dir already minted by `createChatDir` (eager connect) so the
  // ACP cwd never moves across the first send; omit to let the backend mint one.
  existingDir?: string
): Promise<CreateChatConversationResult> {
  return getTransport().call("create_chat_conversation", {
    agentType,
    title: title ?? null,
    existingDir: existingDir ?? null,
  })
}

/**
 * Eagerly create a chat-mode scratch directory (filesystem only — no DB rows)
 * and return its path, so a chat draft can connect ACP at a real cwd the instant
 * "no-folder mode" is selected, before any first prompt.
 */
export async function createChatDir(): Promise<CreateChatDirResult> {
  return getTransport().call("create_chat_dir", {})
}

export async function updateConversationStatus(
  conversationId: number,
  status: string
): Promise<void> {
  return getTransport().call("update_conversation_status", {
    conversationId,
    status,
  })
}

export async function updateConversationModel(
  conversationId: number,
  model: string
): Promise<void> {
  return getTransport().call("update_conversation_model", {
    conversationId,
    model,
  })
}

export async function updateConversationTitle(
  conversationId: number,
  title: string
): Promise<void> {
  return getTransport().call("update_conversation_title", {
    conversationId,
    title,
  })
}

export async function updateConversationPinned(
  conversationId: number,
  pinned: boolean
): Promise<void> {
  return getTransport().call("update_conversation_pinned", {
    conversationId,
    pinned,
  })
}

export async function deleteConversation(
  conversationId: number
): Promise<void> {
  return getTransport().call("delete_conversation", { conversationId })
}

// Folder command management

export async function listFolderCommands(
  folderId: number
): Promise<FolderCommand[]> {
  return getTransport().call("list_folder_commands", { folderId })
}

export async function createFolderCommand(
  folderId: number,
  name: string,
  command: string
): Promise<FolderCommand> {
  return getTransport().call("create_folder_command", {
    folderId,
    name,
    command,
  })
}

export async function updateFolderCommand(
  id: number,
  name?: string,
  command?: string,
  sortOrder?: number
): Promise<FolderCommand> {
  return getTransport().call("update_folder_command", {
    id,
    name: name ?? null,
    command: command ?? null,
    sortOrder: sortOrder ?? null,
  })
}

export async function deleteFolderCommand(id: number): Promise<void> {
  return getTransport().call("delete_folder_command", { id })
}

export async function reorderFolderCommands(
  folderId: number,
  ids: number[]
): Promise<void> {
  return getTransport().call("reorder_folder_commands", { folderId, ids })
}

export async function bootstrapFolderCommandsFromPackageJson(
  folderId: number,
  folderPath: string
): Promise<FolderCommand[]> {
  return getTransport().call("bootstrap_folder_commands_from_package_json", {
    folderId,
    folderPath,
  })
}

// Quick message management

export async function quickMessagesList(): Promise<QuickMessage[]> {
  return getTransport().call("quick_messages_list")
}

export async function scenariosCatalog(): Promise<ScenarioCatalog> {
  return getTransport().call("scenarios_catalog")
}

export async function quickMessagesCreate(params: {
  title: string
  content: string
}): Promise<QuickMessage> {
  return getTransport().call("quick_messages_create", {
    title: params.title,
    content: params.content,
  })
}

export async function quickMessagesUpdate(params: {
  id: number
  title?: string
  content?: string
}): Promise<QuickMessage> {
  return getTransport().call("quick_messages_update", {
    id: params.id,
    title: params.title ?? null,
    content: params.content ?? null,
  })
}

export async function quickMessagesDelete(id: number): Promise<void> {
  return getTransport().call("quick_messages_delete", { id })
}

export async function quickMessagesReorder(ids: number[]): Promise<void> {
  return getTransport().call("quick_messages_reorder", { ids })
}

// Automations

export async function automationList(): Promise<Automation[]> {
  return getTransport().call("automation_list")
}

export async function automationTemplateList(): Promise<
  AutomationTemplateInfo[]
> {
  return getTransport().call("automation_template_list")
}

export async function automationGet(id: number): Promise<Automation> {
  return getTransport().call("automation_get", { id })
}

export async function automationRuns(
  automationId: number,
  limit = 100
): Promise<AutomationRun[]> {
  return getTransport().call("automation_runs", { automationId, limit })
}

export async function automationCreate(
  draft: AutomationDraft
): Promise<Automation> {
  return getTransport().call("automation_create", { draft })
}

export async function automationUpdate(
  id: number,
  draft: AutomationDraft
): Promise<Automation> {
  return getTransport().call("automation_update", { id, draft })
}

export async function automationSetEnabled(
  id: number,
  enabled: boolean
): Promise<Automation> {
  return getTransport().call("automation_set_enabled", { id, enabled })
}

export async function automationDelete(id: number): Promise<void> {
  return getTransport().call("automation_delete", { id })
}

export async function automationMarkSeen(): Promise<void> {
  return getTransport().call("automation_mark_seen")
}

/** Authoritative "next run" preview — same evaluator as the scheduler. Returns
 *  an ISO timestamp, or null if the cron has no future occurrence. */
export async function automationComputeNextRun(
  cron: string,
  timezone: string
): Promise<string | null> {
  return getTransport().call("automation_compute_next_run", { cron, timezone })
}

export async function automationDraftFromConversation(
  conversationId: number,
  options?: { timeoutMs?: number }
): Promise<AutomationDraftSource> {
  return getTransport().call(
    "automation_draft_from_conversation",
    {
      conversationId,
    },
    options
  )
}

/** Fire an automation immediately, bypassing its schedule. Returns the run id. */
export async function automationRunNow(automationId: number): Promise<number> {
  return getTransport().call("automation_run_now", { automationId })
}

export interface AutomationRunQuery {
  retryable?: boolean
  automationId?: number
  folderId?: number
  status?: string
  trigger?: string
  search?: string
  offset?: number
}

export async function automationRunHistory(query: AutomationRunQuery): Promise<{
  runs: AutomationRun[]
  total: number
}> {
  return getTransport().call("automation_run_history", { query })
}

export async function automationRetryRun(runId: number): Promise<number> {
  return getTransport().call("automation_retry_run", { runId })
}

export async function automationGetRun(runId: number): Promise<AutomationRun> {
  return getTransport().call("automation_get_run", { runId })
}

export async function automationRetryRuns(runIds: number[]): Promise<number> {
  return getTransport().call("automation_retry_runs", { runIds })
}

/** Cancel an in-flight (or clear a wedged) run. */
export async function automationCancelRun(runId: number): Promise<void> {
  return getTransport().call("automation_cancel_run", { runId })
}

// Directory browser (for web/server mode)

export async function getHomeDirectory(): Promise<string> {
  return getTransport().call("get_home_directory")
}

export async function getUserMemorySettings(): Promise<UserMemorySettingsSnapshot> {
  return getTransport().call("get_user_memory_settings")
}

export async function appendUserMemoryDirect(
  request: AppendUserMemoryRequest
): Promise<UserMemoryAppendResult> {
  return getTransport().call("append_user_memory_direct", { request })
}

export async function correctUserMemory(
  request: CorrectUserMemoryRequest
): Promise<CorrectUserMemoryResult> {
  return getTransport().call("correct_user_memory", { request })
}

export async function updateUserMemorySettings(
  request: UserMemoryUpdateRequest
): Promise<UserMemoryUpdateResult> {
  return getTransport().call("update_user_memory_settings", { request })
}

export async function listUserMemoryCandidates(
  request: UserMemoryCandidateListRequest
): Promise<UserMemoryCandidatePage> {
  return getTransport().call("list_user_memory_candidates", { request })
}

export async function resolveUserMemoryCandidate(
  request: UserMemoryCandidateResolveRequest
): Promise<UserMemoryCandidateResolutionResult> {
  return getTransport().call("resolve_user_memory_candidate", { request })
}

export async function deleteUserMemoryCandidate(
  request: UserMemoryCandidateDeleteRequest
): Promise<UserMemoryCandidateDeleteResult> {
  return getTransport().call("delete_user_memory_candidate", { request })
}

export async function getUserMemoryHarvestStatus(): Promise<UserMemoryHarvestStatus> {
  return getTransport().call("get_user_memory_harvest_status")
}

export async function rescanUserMemoryHarvest(
  execute: boolean
): Promise<UserMemoryHarvestRescanResult> {
  return getTransport().call("rescan_user_memory_harvest", { execute })
}

export async function rebuildUserMemoryCandidateIndex(
  execute: boolean
): Promise<UserMemoryCandidateIndexRebuildResult> {
  return getTransport().call("rebuild_user_memory_candidate_index", { execute })
}

export async function listDirectoryEntries(
  path: string
): Promise<DirectoryEntry[]> {
  return getTransport().call("list_directory_entries", { path })
}

export async function listDirectoryWithFiles(
  path: string
): Promise<DirectoryItem[]> {
  return getTransport().call("list_directory_with_files", { path })
}

// Hard ceiling for a single uploaded attachment, kept in lockstep with the
// server and remote proxy limits. Local path-backed files above this threshold
// are handled by the desktop staging fallback instead of being uploaded.
export const UPLOAD_MAX_BYTES = 100 * 1024 * 1024

// `btoa` only accepts a binary string, and `String.fromCharCode(...bytes)`
// hits the call-stack limit somewhere around a few hundred KB. Chunk the
// buffer so a large upload encodes without blowing the stack.
function arrayBufferToBase64(buf: ArrayBuffer): string {
  const bytes = new Uint8Array(buf)
  let binary = ""
  const chunkSize = 0x8000
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const slice = bytes.subarray(i, i + chunkSize) as unknown as number[]
    binary += String.fromCharCode.apply(null, slice)
  }
  return btoa(binary)
}

// i18n_key values the Rust upload layer stamps via `with_i18n` and that
// the frontend branches on. MUST stay in lockstep with the Rust
// constants `UPLOAD_I18N_KEY_TOO_LARGE` / `UPLOAD_I18N_KEY_NOT_A_FILE`
// in `src-tauri/src/app_error.rs`. If either side renames the literal,
// the Rust unit test
// `commands::remote_proxy::tests::upload_i18n_keys_have_expected_values`
// fails — that's the CI tripwire keeping the two languages aligned.
export const UPLOAD_I18N_KEY_TOO_LARGE = "errors.upload.tooLarge"
export const UPLOAD_I18N_KEY_NOT_A_FILE = "errors.upload.notAFile"
export const UPLOAD_I18N_KEY_QUOTA_EXCEEDED = "errors.upload.quotaExceeded"
export const CHAT_IMAGE_I18N_KEY_TOO_LARGE = "errors.chatImage.tooLarge"

// Structured error thrown by the upload functions when an attachment
// would be empty (0 bytes). Callers should recognize it and silently
// skip — attaching a zero-byte ResourceLink would be a no-op for the
// agent and a confusing chip in the UI. Modeled as a real `Error`
// subclass so it carries a proper stack trace through async pipelines
// (a bare object literal would lose that), and so existing `instanceof
// Error` catch-rendering in the UI doesn't see an undefined `message`.
//
// The `code` field is preserved for the legacy duck-type check path —
// any callers still inspecting `.code === UPLOAD_ERROR_EMPTY` continue
// to work, but new code should rely on `isEmptyAttachmentError` or
// `instanceof EmptyAttachmentError`.
export const UPLOAD_ERROR_EMPTY = "attachment_empty"

export class EmptyAttachmentError extends Error {
  readonly code = UPLOAD_ERROR_EMPTY
  readonly fileName: string

  constructor(fileName: string) {
    super(`Empty file skipped: ${fileName}`)
    this.name = "EmptyAttachmentError"
    this.fileName = fileName
  }
}

export function isEmptyAttachmentError(err: unknown): boolean {
  if (err instanceof EmptyAttachmentError) return true
  // Tolerate the older bare-object shape so anything thrown through an
  // IPC boundary (which strips the class identity) still gets caught.
  return (
    typeof err === "object" &&
    err !== null &&
    "code" in err &&
    (err as { code?: string }).code === UPLOAD_ERROR_EMPTY
  )
}

export async function stageLocalChatAttachment(
  sourcePath: string,
  chatDir: string
): Promise<string> {
  await requireFileUploadCapability()
  const result = await getShellTransport().call<{ path: string }>(
    "stage_chat_attachment",
    { sourcePath, chatDir }
  )
  return result.path
}

export async function prepareConversationFile(
  path: string,
  mimeType: string,
  resourceContext?: ChatImageStorageOptions["resourceContext"]
) {
  await requireFileUploadCapability()
  return getTransport().call<string | null>("prepare_conversation_file", {
    path,
    mimeType,
    resourceContext,
  })
}

async function stageLocalChatAttachmentFile(
  file: File,
  sessionId?: string | null,
  chatDir?: string | null
): Promise<UploadAttachmentResult> {
  const dataBase64 = arrayBufferToBase64(await file.arrayBuffer())
  const result = await getShellTransport().call<{ path: string }>(
    "stage_chat_attachment_bytes",
    {
      chatDir: chatDir ?? null,
      sessionId: sessionId ?? null,
      fileName: file.name,
      dataBase64,
    }
  )
  return {
    path: result.path,
    name: file.name,
    size: file.size,
    mimeType: file.type || null,
  }
}

// Upload a single attachment to the server.
//
// Web mode: streams the file via multipart/form-data to the same origin the
// page was served from. Desktop + remote workspace: routes through the Rust
// `remote_upload_attachment` command, because the webview's `fetch` can't
// hit a plain `http://` remote (mixed-content rules block secure-context
// requests). Returns the server-side absolute path so the caller can attach
// it as a `file://` ResourceLink — identical shape on both transports.
export async function uploadAttachment(
  file: File,
  sessionId?: string | null,
  chatDir?: string | null
): Promise<UploadAttachmentResult> {
  await requireFileUploadCapability()
  if (file.size === 0) {
    // Skip empty files at the entry — both the web and remote-desktop
    // transports would otherwise dutifully POST a zero-byte multipart part
    // (the server records it under `~/.iyw-claw/uploads/<bucket>/...`), and
    // we'd attach a ResourceLink to an empty file. Throw the sentinel and
    // let the pool's catch block log + continue.
    throw new EmptyAttachmentError(file.name)
  }
  const remoteId = getActiveRemoteConnectionId()
  if (isDesktop() && remoteId !== null) {
    const buf = await file.arrayBuffer()
    // `getShellTransport()` resolves to the local Tauri transport even when
    // a `RemoteDesktopTransport` is configured — we deliberately want the
    // local IPC here, not the proxy, because `remote_upload_attachment`
    // lives on this desktop binary.
    return getShellTransport().call<UploadAttachmentResult>(
      "remote_upload_attachment",
      {
        connectionId: remoteId,
        fileName: file.name,
        mimeType: file.type || null,
        sessionId: sessionId ?? null,
        dataBase64: arrayBufferToBase64(buf),
      }
    )
  }
  if (isDesktop()) {
    return stageLocalChatAttachmentFile(file, sessionId, chatDir)
  }

  const token = getIywClawToken()
  const form = new FormData()
  form.append("file", file, file.name)
  if (sessionId) form.append("session_id", sessionId)

  const res = await fetch(`${window.location.origin}/api/upload_attachment`, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}` },
    body: form,
  })
  if (res.status === 401) {
    notifyWebUnauthorized()
    throw new Error("Unauthorized")
  }
  if (!res.ok) {
    const err = await res.json().catch(() => ({
      code: "network_error",
      message: `HTTP ${res.status}`,
    }))
    throw err
  }
  return res.json()
}

const REMOTE_CHAT_IMAGE_CHUNK_BYTES = 512 * 1024

async function uploadRemoteDesktopChatImage(
  file: File,
  connectionId: number | null,
  options: ChatImageStorageOptions
): Promise<PreparedChatImage> {
  const shell = getShellTransport()
  let uploadId: string | null = null
  try {
    const begun = await shell.call<{ uploadId: string }>(
      "remote_chat_image_upload_begin",
      {
        fileName: file.name,
        mimeType: options.mimeType ?? "",
        expectedBytes: file.size,
      }
    )
    uploadId = begun.uploadId
    let offset = 0
    while (offset < file.size) {
      const end = Math.min(offset + REMOTE_CHAT_IMAGE_CHUNK_BYTES, file.size)
      const bytes = new Uint8Array(await file.slice(offset, end).arrayBuffer())
      if (bytes.length === 0) {
        throw new Error("Image upload chunk was empty")
      }
      const nextOffset = await shell.call<number>(
        "remote_chat_image_upload_append",
        {
          uploadId,
          offset,
          chunk: Array.from(bytes),
        }
      )
      if (nextOffset <= offset || nextOffset > file.size) {
        throw new Error("Image upload offset did not advance")
      }
      offset = nextOffset
    }
    const result = await shell.call<PreparedChatImage>(
      "remote_chat_image_upload_finish",
      {
        connectionId,
        uploadId,
        sessionId: options.sessionId ?? null,
        chatDir: options.chatDir ?? null,
        resourceContext: options.resourceContext ?? null,
      }
    )
    uploadId = null
    return result
  } finally {
    if (uploadId) {
      await shell
        .call("remote_chat_image_upload_abort", { uploadId })
        .catch((error) =>
          console.warn("[api] failed to abort image upload", { error })
        )
    }
  }
}

/** Stream an original image to the current server's managed upload area. */
export interface ChatImageStorageOptions {
  sessionId?: string | null
  chatDir?: string | null
  mimeType?: string | null
  resourceContext?: {
    agentType?: AgentType | null
    modelId?: string | null
  } | null
}

export async function uploadChatImage(
  file: File,
  options: ChatImageStorageOptions = {}
): Promise<PreparedChatImage> {
  await requireFileUploadCapability()
  const sourceBytes = file.size
  file = await normalizeChatImageFile(file, options.mimeType)
  if (isDesktop()) {
    const connectionId = getActiveRemoteConnectionId()
    const uploadMime = file.type || options.mimeType || ""
    const prepared = await uploadRemoteDesktopChatImage(file, connectionId, {
      ...options,
      mimeType: uploadMime,
    })
    return { ...prepared, sourceBytes }
  }
  const form = new FormData()
  form.append("file", file, file.name)
  if (options.sessionId) form.append("session_id", options.sessionId)
  if (options.chatDir) form.append("chat_dir", options.chatDir)
  if (options.resourceContext)
    form.append("resource_context", JSON.stringify(options.resourceContext))
  const response = await fetch(
    `${window.location.origin}/api/upload_chat_image`,
    {
      method: "POST",
      headers: { Authorization: `Bearer ${getIywClawToken()}` },
      body: form,
    }
  )
  if (response.status === 401) {
    notifyWebUnauthorized()
    throw new Error("Unauthorized")
  }
  if (!response.ok) {
    throw await response.json().catch(() => ({
      code: "network_error",
      message: `HTTP ${response.status}`,
    }))
  }
  return { ...(await response.json()), sourceBytes }
}

/** Stream a desktop-local image path to the active remote workspace server. */
export async function uploadLocalChatImagePathToRemote(
  path: string,
  options: ChatImageStorageOptions = {}
): Promise<PreparedChatImage> {
  await requireFileUploadCapability()
  const connectionId = getActiveRemoteConnectionId()
  if (connectionId === null) {
    throw new Error("No active remote workspace")
  }
  if (imageMimeTypeFromPath(path) === "image/avif") {
    const file = await readAvifPath(path, getShellTransport())
    return uploadChatImage(file, options)
  }
  return getShellTransport().call<PreparedChatImage>(
    "remote_upload_chat_image_path",
    {
      connectionId,
      path,
      sessionId: options.sessionId ?? null,
      chatDir: options.chatDir ?? null,
      resourceContext: options.resourceContext ?? null,
    }
  )
}

// Upload a file picked from the desktop machine's filesystem to the remote
// iyw-claw-server bound to the current window. The Tauri-native drag-drop event
// hands us OS paths (not `File` objects), so we read the bytes via Rust,
// then reuse the same `remote_upload_attachment` channel. Only callable from
// a window that has a remote workspace attached; non-remote callers should
// continue to use `appendResourceAttachments` with the local path directly.
export async function uploadLocalPathToRemote(
  path: string,
  sessionId?: string | null
): Promise<UploadAttachmentResult> {
  await requireFileUploadCapability()
  const remoteId = getActiveRemoteConnectionId()
  if (remoteId === null) {
    throw new Error(
      "uploadLocalPathToRemote requires an active remote workspace"
    )
  }
  const shell = getShellTransport()
  const file = await shell.call<{
    fileName: string
    mimeType: string | null
    size: number
    dataBase64: string
  }>("read_local_file_for_upload", { path })
  if (file.size === 0) {
    // Mirror the `uploadAttachment` empty-file guard. The Rust side
    // already read the bytes, so we've paid the cost — drop on the
    // floor here rather than send a zero-byte multipart upstream.
    throw new EmptyAttachmentError(file.fileName)
  }
  return shell.call<UploadAttachmentResult>("remote_upload_attachment", {
    connectionId: remoteId,
    fileName: file.fileName,
    mimeType: file.mimeType,
    sessionId: sessionId ?? null,
    dataBase64: file.dataBase64,
  })
}

/** Read a local desktop path as base64 without going through the active remote
 * workspace transport. This is used when an image must remain an ACP image
 * block instead of becoming a server-side file resource. */
export async function readLocalFileBase64(
  path: string,
  maxBytes?: number
): Promise<string> {
  return getShellTransport().call("read_file_base64", {
    path,
    maxBytes: maxBytes ?? null,
  })
}

export interface PreparedChatImage {
  url: string | null
  data: string | null
  localPath: string | null
  mimeType: string
  name: string
  sourceBytes: number
  derivedBytes: number
  width: number
  height: number
}

export async function prepareChatImagePath(
  path: string,
  source: "local" | "workspace" = "local",
  options: ChatImageStorageOptions = {}
): Promise<PreparedChatImage> {
  await requireFileUploadCapability()
  const transport = source === "local" ? getShellTransport() : getTransport()
  if (imageMimeTypeFromPath(path) === "image/avif") {
    const file = await readAvifPath(path, transport)
    if (isDesktop() && source === "local") {
      const converted = await normalizeChatImageFile(file)
      const prepared = await uploadRemoteDesktopChatImage(converted, null, {
        ...options,
        mimeType: converted.type,
      })
      return { ...prepared, sourceBytes: file.size }
    }
    return uploadChatImage(file, options)
  }
  return transport.call("prepare_chat_image", {
    path,
    chatDir: options.chatDir ?? null,
    sessionId: options.sessionId ?? null,
    resourceContext: options.resourceContext ?? null,
  })
}

async function readAvifPath(
  path: string,
  transport: ReturnType<typeof getTransport>
): Promise<File> {
  const encoded = await transport.call<string>("read_file_base64", {
    path,
    maxBytes: CHAT_IMAGE_SOURCE_MAX_BYTES,
  })
  const bytes = Uint8Array.from(atob(encoded), (character) =>
    character.charCodeAt(0)
  )
  const name = path.split(/[/\\]/).pop() || "image.avif"
  return new File([bytes], name, { type: "image/avif" })
}

// ─── Workspace file upload / download ───
//
// Issue #179: in server mode the user has no native file dialog, so the
// file-tree context menu offers explicit upload + download actions
// against these endpoints. The local desktop build (no remote) uses OS
// dialogs instead, so these helpers throw there. A remote-desktop
// window is a Tauri runtime but its file ops must target the remote
// host — it goes through the `remote_*_workspace_*` proxy commands.

export interface UploadWorkspaceFileResult {
  path: string
  name: string
  size: number
}

/**
 * Returns true when the current window can drive these helpers. Both
 * pure-web mode and remote-desktop mode qualify; only a local-desktop
 * Tauri window (no remote binding) is rejected, because it has its own
 * native file dialogs and these helpers would just be the wrong tool.
 */
function isWorkspaceFileApiAvailable(): boolean {
  return !isDesktop() || isRemoteDesktopMode()
}

function assertWorkspaceFileApiAvailable(action: string): void {
  if (!isWorkspaceFileApiAvailable()) {
    throw new Error(
      `${action} is not available in local desktop mode; use the OS file dialogs instead.`
    )
  }
}

async function workspaceFileFetch(
  endpoint: string,
  body: BodyInit,
  isMultipart: boolean
): Promise<Response> {
  const token = getIywClawToken()
  const headers: Record<string, string> = {
    Authorization: `Bearer ${token}`,
  }
  if (!isMultipart) {
    headers["Content-Type"] = "application/json"
  }
  const res = await fetch(`${window.location.origin}/api/${endpoint}`, {
    method: "POST",
    headers,
    body,
  })
  if (res.status === 401) {
    notifyWebUnauthorized()
    throw new Error("Unauthorized")
  }
  if (!res.ok) {
    const err = await res.json().catch(() => ({
      code: "network_error",
      message: `HTTP ${res.status}`,
    }))
    throw err
  }
  return res
}

export interface UploadWorkspaceFileArgs {
  rootPath: string
  targetPath: string
  file: File
  relativePath?: string | null
  signal?: AbortSignal
  /**
   * Byte-level progress callback fired on the request body as the
   * browser uploads it. `total` may equal 0 on streams where the size
   * is not pre-computable (rare for `File` objects but possible for
   * `Blob` slices) — callers should treat 0 as "unknown" rather than
   * "complete".
   */
  onProgress?: (loaded: number, total: number) => void
}

/**
 * Upload one workspace file. Two transports:
 *
 *   - **Web** — `XMLHttpRequest` direct to `/api/upload_workspace_file`,
 *     so we get byte-level upload progress and `AbortSignal` honoring.
 *   - **Remote desktop** — uses `uploadWorkspaceLocalPathsToRemote` with
 *     native file paths. Browser `File` objects are intentionally rejected
 *     there because Tauri IPC is not a streaming binary transport.
 *
 * Empty files are allowed: a workspace legitimately contains zero-byte
 * placeholders (`.gitkeep`, `__init__.py`). The chat-attachment uploader
 * still rejects them because feeding nothing to an LLM is meaningless,
 * but here we forward whatever the user picked.
 */
export async function uploadWorkspaceFile(
  args: UploadWorkspaceFileArgs
): Promise<UploadWorkspaceFileResult> {
  assertWorkspaceFileApiAvailable("uploadWorkspaceFile")
  await requireFileUploadCapability()

  if (isRemoteDesktopMode()) {
    throw new Error(
      "uploadWorkspaceFile requires browser File input; use uploadWorkspaceLocalPathsToRemote in remote desktop mode"
    )
  }

  return new Promise<UploadWorkspaceFileResult>((resolve, reject) => {
    const token = getIywClawToken()
    const xhr = new XMLHttpRequest()
    xhr.open("POST", `${window.location.origin}/api/upload_workspace_file`)
    xhr.setRequestHeader("Authorization", `Bearer ${token}`)

    if (args.onProgress) {
      const onProgress = args.onProgress
      xhr.upload.onprogress = (event) => {
        if (event.lengthComputable) {
          onProgress(event.loaded, event.total)
        }
      }
    }

    xhr.onload = () => {
      if (xhr.status === 401) {
        notifyWebUnauthorized()
        reject(new Error("Unauthorized"))
        return
      }
      if (xhr.status < 200 || xhr.status >= 300) {
        let err: unknown
        try {
          err = JSON.parse(xhr.responseText) as unknown
        } catch {
          err = {
            code: "network_error",
            message: `HTTP ${xhr.status}`,
          }
        }
        reject(err)
        return
      }
      try {
        resolve(JSON.parse(xhr.responseText) as UploadWorkspaceFileResult)
      } catch (e) {
        reject(e instanceof Error ? e : new Error(String(e)))
      }
    }
    xhr.onerror = () => reject(new Error("Network error during upload"))
    xhr.onabort = () => reject(new DOMException("Upload aborted", "AbortError"))

    // Wire the AbortSignal. The listener is removed on `loadend` so a
    // long-lived controller shared across many sequential uploads
    // doesn't leak listeners (the parent XHR will have been GC'd
    // anyway, but the listener kept a strong reference until then).
    if (args.signal) {
      if (args.signal.aborted) {
        xhr.abort()
        return
      }
      const signal = args.signal
      const onAbort = () => xhr.abort()
      signal.addEventListener("abort", onAbort, { once: true })
      xhr.addEventListener("loadend", () => {
        signal.removeEventListener("abort", onAbort)
      })
    }

    // Order matters: the backend reads text fields before the `file`
    // stream so it can resolve the destination before any bytes land.
    const form = new FormData()
    form.append("root_path", args.rootPath)
    form.append("target_path", args.targetPath)
    if (args.relativePath) {
      form.append("relative_path", args.relativePath)
    }
    form.append("file", args.file, args.file.name)
    xhr.send(form)
  })
}

export interface RemoteWorkspaceUploadPathEntry {
  localPath: string
  relativePath?: string | null
}

export interface RemoteWorkspaceUploadPathsResult {
  transferId: string
  files: UploadWorkspaceFileResult[]
  bytes: number
}

export async function uploadWorkspaceLocalPathsToRemote(args: {
  rootPath: string
  targetPath: string
  entries: RemoteWorkspaceUploadPathEntry[]
}): Promise<RemoteWorkspaceUploadPathsResult> {
  await requireFileUploadCapability()
  const connectionId = getActiveRemoteConnectionId()
  if (connectionId === null) {
    throw new Error(
      "uploadWorkspaceLocalPathsToRemote: no active remote connection"
    )
  }
  try {
    return await getShellTransport().call<RemoteWorkspaceUploadPathsResult>(
      "remote_upload_workspace_paths",
      {
        connectionId,
        rootPath: args.rootPath,
        targetPath: args.targetPath,
        entries: args.entries,
      }
    )
  } catch (err) {
    if (isRemoteAuthenticationFailed(err)) {
      notifyRemoteDesktopUnauthorized()
    }
    throw err
  }
}

export interface WorkspaceTransferProgress {
  transferId: string
  direction: "upload" | "download"
  loaded: number
  total: number | null
  state: "running" | "done" | "cancelled" | "error"
  path?: string | null
  error?: string | null
}

export async function listenWorkspaceTransferProgress(
  handler: (event: WorkspaceTransferProgress) => void
): Promise<() => void> {
  if (!isDesktop()) return () => {}
  const { listen } = await import("@tauri-apps/api/event")
  return listen<WorkspaceTransferProgress>(
    "workspace://transfer-progress",
    (event) => handler(event.payload)
  )
}

export async function cancelWorkspaceTransfer(
  transferId: string
): Promise<boolean> {
  return getShellTransport().call<boolean>("remote_cancel_workspace_transfer", {
    transferId,
  })
}

function isRemoteAuthenticationFailed(err: unknown): boolean {
  return (
    typeof err === "object" &&
    err !== null &&
    "code" in err &&
    (err as { code?: unknown }).code === "authentication_failed"
  )
}

export function isUploadAbortError(err: unknown): boolean {
  return err instanceof DOMException && err.name === "AbortError"
}

interface WorkspaceDownloadTicket {
  ticket: string
  url: string
  filename: string
  expiresAt: number
}

type WorkspaceDownloadKind = "file" | "dir"

function openBrowserDownloadUrl(url: string, filename: string): void {
  const anchor = document.createElement("a")
  anchor.href = url
  anchor.download = filename
  anchor.rel = "noopener"
  document.body.appendChild(anchor)
  anchor.click()
  anchor.remove()
}

async function createWorkspaceDownloadTicket(args: {
  rootPath: string
  path: string
  kind: WorkspaceDownloadKind
}): Promise<WorkspaceDownloadTicket> {
  const res = await workspaceFileFetch(
    "workspace_download_ticket",
    JSON.stringify(args),
    false
  )
  return res.json()
}

/**
 * Sentinel return from a remote-desktop download path when the user
 * cancels the Tauri save dialog. Web mode never returns this — the
 * browser owns the download manager and there's no per-call cancel.
 */
export const WORKSPACE_DOWNLOAD_CANCELLED = "cancelled" as const

export type WorkspaceDownloadResult =
  | { status: "started" }
  | { status: "done"; savedPath?: string; bytes?: number; transferId?: string }
  | { status: typeof WORKSPACE_DOWNLOAD_CANCELLED }

export async function downloadWorkspaceFile(
  rootPath: string,
  path: string,
  fileName: string
): Promise<WorkspaceDownloadResult> {
  assertWorkspaceFileApiAvailable("downloadWorkspaceFile")

  if (isRemoteDesktopMode()) {
    return downloadWorkspaceViaRemoteProxy({
      endpoint: "remote_download_workspace_file",
      rootPath,
      path,
      suggestedName: fileName,
    })
  }

  const ticket = await createWorkspaceDownloadTicket({
    rootPath,
    path,
    kind: "file",
  })
  if (!fileName || fileName === ticket.filename) {
    openBrowserDownloadUrl(ticket.url, ticket.filename || fileName)
    return { status: "started" }
  }
  // 服务端响应头会覆盖下载名称，改用 Blob URL 保留调用方指定的名称。
  const response = await fetch(ticket.url)
  if (!response.ok) throw new Error(`HTTP ${response.status}`)
  const url = URL.createObjectURL(await response.blob())
  try {
    openBrowserDownloadUrl(url, fileName)
  } finally {
    URL.revokeObjectURL(url)
  }
  return { status: "started" }
}

export async function downloadWorkspaceDir(
  rootPath: string,
  path: string,
  dirName: string
): Promise<WorkspaceDownloadResult> {
  assertWorkspaceFileApiAvailable("downloadWorkspaceDir")

  if (isRemoteDesktopMode()) {
    return downloadWorkspaceViaRemoteProxy({
      endpoint: "remote_download_workspace_dir",
      rootPath,
      path,
      suggestedName: `${dirName}.zip`,
    })
  }

  const ticket = await createWorkspaceDownloadTicket({
    rootPath,
    path,
    kind: "dir",
  })
  openBrowserDownloadUrl(ticket.url, ticket.filename || `${dirName}.zip`)
  return { status: "started" }
}

async function downloadWorkspaceViaRemoteProxy(opts: {
  endpoint: "remote_download_workspace_file" | "remote_download_workspace_dir"
  rootPath: string
  path: string
  suggestedName: string
}): Promise<WorkspaceDownloadResult> {
  const connectionId = getActiveRemoteConnectionId()
  if (connectionId === null) {
    throw new Error(
      "downloadWorkspaceFile (remote): no active remote connection"
    )
  }
  const { save } = await import("@tauri-apps/plugin-dialog")
  const savePath = await save({ defaultPath: opts.suggestedName })
  if (!savePath) {
    return { status: WORKSPACE_DOWNLOAD_CANCELLED }
  }
  const { invoke } = await import("@tauri-apps/api/core")
  let result: { transferId: string; bytes: number }
  try {
    result = await invoke<{ transferId: string; bytes: number }>(
      opts.endpoint,
      {
        connectionId,
        rootPath: opts.rootPath,
        path: opts.path,
        savePath,
      }
    )
  } catch (err) {
    if (isRemoteAuthenticationFailed(err)) {
      notifyRemoteDesktopUnauthorized()
    }
    throw err
  }
  return {
    status: "done",
    savedPath: savePath,
    bytes: result.bytes,
    transferId: result.transferId,
  }
}

// File tree and git log commands

export async function getFileTree(
  path: string,
  maxDepth?: number
): Promise<FileTreeNode[]> {
  return getTransport().call("get_file_tree", {
    path,
    maxDepth: maxDepth ?? null,
  })
}

export async function startWorkspaceStateStream(
  rootPath: string,
  wantsTreeGit = true
): Promise<WorkspaceSnapshotResponse> {
  return getTransport().call("start_workspace_state_stream", {
    rootPath,
    wantsTreeGit,
  })
}

export async function stopWorkspaceStateStream(
  rootPath: string,
  wantsTreeGit = true
): Promise<void> {
  return getTransport().call("stop_workspace_state_stream", {
    rootPath,
    wantsTreeGit,
  })
}

export async function getWorkspaceSnapshot(
  rootPath: string,
  sinceSeq?: number
): Promise<WorkspaceSnapshotResponse> {
  return getTransport().call("get_workspace_snapshot", {
    rootPath,
    sinceSeq: sinceSeq ?? null,
  })
}

export async function readFileBase64(
  path: string,
  maxBytes?: number
): Promise<string> {
  return getTransport().call("read_file_base64", {
    path,
    maxBytes: maxBytes ?? null,
  })
}

// Workspace-confined base64 read: `path` is relative to `rootPath` and is
// canonicalized server-side (resolving symlinks), so it can never read outside
// the workspace. Used by the HTML preview to inline local sub-resources safely.
export async function readWorkspaceFileBase64(
  rootPath: string,
  path: string,
  maxBytes?: number
): Promise<string> {
  return getTransport().call("read_workspace_file_base64", {
    rootPath,
    path,
    maxBytes: maxBytes ?? null,
  })
}

export async function workspaceFileExists(
  rootPath: string,
  path: string
): Promise<boolean> {
  return getTransport().call("workspace_file_exists", { rootPath, path })
}

export async function readFilePreview(
  rootPath: string,
  path: string,
  maxBytes?: number
): Promise<FilePreviewContent> {
  return getTransport().call("read_file_preview", {
    rootPath,
    path,
    maxBytes: maxBytes ?? null,
  })
}

export async function readFileForEdit(
  rootPath: string,
  path: string
): Promise<FileEditContent> {
  return getTransport().call("read_file_for_edit", { rootPath, path })
}

export async function saveFileContent(
  rootPath: string,
  path: string,
  content: string,
  expectedEtag?: string | null
): Promise<FileSaveResult> {
  return getTransport().call("save_file_content", {
    rootPath,
    path,
    content,
    expectedEtag: expectedEtag ?? null,
  })
}

export async function saveFileCopy(
  rootPath: string,
  path: string,
  content: string
): Promise<FileSaveResult> {
  return getTransport().call("save_file_copy", {
    rootPath,
    path,
    content,
  })
}

export async function renameFileTreeEntry(
  rootPath: string,
  path: string,
  newName: string
): Promise<string> {
  return getTransport().call("rename_file_tree_entry", {
    rootPath,
    path,
    newName,
  })
}

export async function deleteFileTreeEntry(
  rootPath: string,
  path: string
): Promise<void> {
  return getTransport().call("delete_file_tree_entry", { rootPath, path })
}

export async function createFileTreeEntry(
  rootPath: string,
  path: string,
  name: string,
  kind: "file" | "dir"
): Promise<string> {
  return getTransport().call("create_file_tree_entry", {
    rootPath,
    path,
    name,
    kind,
  })
}

export async function gitLog(
  path: string,
  limit?: number,
  branch?: string,
  remote?: string
): Promise<GitLogResult> {
  return getTransport().call("git_log", {
    path,
    limit: limit ?? null,
    branch: branch ?? null,
    remote: remote ?? null,
  })
}

export async function gitCommitBranches(
  path: string,
  commit: string
): Promise<string[]> {
  return getTransport().call("git_commit_branches", { path, commit })
}

export async function gitReset(
  path: string,
  commit: string,
  mode: GitResetMode
): Promise<void> {
  return getTransport().call("git_reset", { path, commit, mode })
}

// Terminal commands

export async function terminalSpawn(
  workingDir: string,
  shell?: string,
  initialCommand?: string,
  terminalId?: string
): Promise<string> {
  return getTransport().call("terminal_spawn", {
    workingDir,
    shell: shell ?? null,
    initialCommand: initialCommand ?? null,
    terminalId: terminalId ?? null,
  })
}

export async function terminalWrite(
  terminalId: string,
  data: string
): Promise<void> {
  return getTransport().call("terminal_write", { terminalId, data })
}

export async function terminalResize(
  terminalId: string,
  cols: number,
  rows: number
): Promise<void> {
  return getTransport().call("terminal_resize", { terminalId, cols, rows })
}

export async function terminalKill(terminalId: string): Promise<void> {
  return getTransport().call("terminal_kill", { terminalId })
}

export async function terminalList(): Promise<TerminalInfo[]> {
  return getTransport().call("terminal_list")
}

// ── Web Server Management ──

export interface WebServerInfo {
  port: number
  token: string
  addresses: string[]
}

export async function startWebServer(params?: {
  port?: number
  host?: string
  token?: string | null
}): Promise<WebServerInfo> {
  return getTransport().call("start_web_server", {
    port: params?.port ?? null,
    host: params?.host ?? null,
    token: params?.token ?? null,
  })
}

export async function stopWebServer(): Promise<void> {
  return getTransport().call("stop_web_server")
}

export async function getWebServerStatus(): Promise<WebServerInfo | null> {
  return getTransport().call("get_web_server_status")
}

export interface WebServiceConfig {
  token: string | null
  port: number | null
  autoStart: boolean
}

export async function getWebServiceConfig(): Promise<WebServiceConfig> {
  return getTransport().call("get_web_service_config")
}

export async function updateWebServiceConfig(
  config: WebServiceConfig
): Promise<WebServiceConfig> {
  return getTransport().call("update_web_service_config", { config })
}

export type WebServicePortState = "free" | "occupied" | "unknown"

export interface WebServicePortProbe {
  port: number
  state: WebServicePortState
}

export async function probeWebServicePort(
  port?: number
): Promise<WebServicePortProbe> {
  return getTransport().call("probe_web_service_port", {
    port: port ?? null,
  })
}

// ── iyw Account ──

export async function iywAccountGetProfile(): Promise<IywAccountProfile> {
  return getTransport().call("iyw_account_get_profile")
}

export async function listGatewayModels(
  agentType?: AgentType
): Promise<unknown> {
  return getTransport().call("iyw_account_list_models", {
    agentType: agentType ?? null,
  })
}

// ── Route groups / channel selection ──
// 路由组就是一个模型名（`route-group:<id>`），随模型选择一起生效；渠道选项随模型
// 目录（`listGatewayModels`）一并下发，不再单独拉取。

export async function getRouteSelection(): Promise<unknown> {
  return getTransport().call("iyw_route_selection_get")
}

export async function setRouteSelection(
  channel: string | null
): Promise<unknown> {
  return getTransport().call("iyw_route_selection_set", { channel })
}

/**
 * 按类别取 Fusion 目录（`image` / `video`）。只读，不写对话模型目录。
 * 设置页用它列出可选模型；不可用于会话内模型选择。
 */
export async function listModelsByType(
  modelType: "image" | "video"
): Promise<unknown> {
  return getTransport().call("iyw_account_models_by_type", {
    modelType,
  })
}

// ── Model availability / default models ──
// 停用要全局生效（会话内选择器、本地模型网关、内置生图/视频工具同一份状态），
// 所以存数据库而不是 localStorage。

export interface ModelAvailabilityPayload {
  disabled: Record<GatewayModelKind, string[]>
  auto: Record<GatewayModelKind, boolean>
  defaults: Record<GatewayModelKind, string | null>
}

export type GatewayModelKind = "chat" | "image" | "video"

export async function getModelAvailability(): Promise<ModelAvailabilityPayload> {
  const result = await getTransport().call<{
    settings: ModelAvailabilityPayload
  }>("iyw_model_availability_get")
  return result.settings
}

export async function setModelAvailability(
  settings: ModelAvailabilityPayload
): Promise<ModelAvailabilityPayload> {
  const result = await getTransport().call<{
    settings: ModelAvailabilityPayload
  }>("iyw_model_availability_set", { settings })
  return result.settings
}

export async function iywAccountGetWechatQrcode(): Promise<IywWechatQrcode> {
  return getTransport().call("iyw_account_get_wechat_qrcode")
}

export async function iywAccountPollWechatLogin(
  qrToken: string
): Promise<IywWechatPollingResult> {
  return getTransport().call("iyw_account_poll_wechat_login", { qrToken })
}

export async function iywAccountLoginWithPassword(params: {
  username: string
  password: string
}): Promise<IywAccountProfile> {
  return getTransport().call("iyw_account_login_with_password", {
    username: params.username,
    password: params.password,
  })
}

export async function iywAccountLogout(): Promise<void> {
  return getTransport().call("iyw_account_logout")
}

// ── Announcements ──

export async function listAnnouncements(): Promise<AnnouncementItem[]> {
  return getTransport().call("iyw_announcements_list")
}

export async function getAnnouncementState(): Promise<AnnouncementState> {
  return getTransport().call("iyw_announcements_state_get")
}

export async function markAnnouncementsRead(ids: string[]): Promise<void> {
  await getTransport().call("iyw_announcements_mark_read", { ids })
}

export async function dismissAnnouncementToday(id: string): Promise<void> {
  await getTransport().call("iyw_announcements_dismiss_today", { id })
}

// ─── Chat Channels ───

export async function listChatChannels(): Promise<ChatChannelInfo[]> {
  return getTransport().call("list_chat_channels")
}

export async function createChatChannel(params: {
  name: string
  channelType: string
  configJson: string
  enabled: boolean
  dailyReportEnabled: boolean
  dailyReportTime?: string | null
}): Promise<ChatChannelInfo> {
  return getTransport().call("create_chat_channel", {
    name: params.name,
    channelType: params.channelType,
    configJson: params.configJson,
    enabled: params.enabled,
    dailyReportEnabled: params.dailyReportEnabled,
    dailyReportTime: params.dailyReportTime ?? null,
  })
}

export async function updateChatChannel(params: {
  id: number
  name?: string | null
  enabled?: boolean | null
  configPatchJson?: string | null
  eventFilterJson?: string | null
  dailyReportEnabled?: boolean | null
  dailyReportTime?: string | null
}): Promise<ChatChannelInfo> {
  return getTransport().call("update_chat_channel", {
    id: params.id,
    name: params.name ?? null,
    enabled: params.enabled ?? null,
    configPatchJson: params.configPatchJson ?? null,
    eventFilterJson: params.eventFilterJson ?? null,
    dailyReportEnabled: params.dailyReportEnabled ?? null,
    dailyReportTime: params.dailyReportTime ?? null,
  })
}

export async function deleteChatChannel(id: number): Promise<void> {
  return getTransport().call("delete_chat_channel", { id })
}

export async function saveChatChannelToken(
  channelId: number,
  token: string,
  configPatchJson?: string | null
): Promise<void> {
  return getTransport().call("save_chat_channel_token", {
    channelId,
    token,
    configPatchJson: configPatchJson ?? null,
  })
}

export async function getChatChannelHasToken(
  channelId: number
): Promise<boolean> {
  return getTransport().call("get_chat_channel_has_token", { channelId })
}

export async function deleteChatChannelToken(channelId: number): Promise<void> {
  return getTransport().call("delete_chat_channel_token", { channelId })
}

export async function connectChatChannel(id: number): Promise<void> {
  // WeCom's first connect may install @wecom/cli via npm before the backend
  // can start polling — leave room well beyond the default 60s.
  return getTransport().call(
    "connect_chat_channel",
    { id },
    {
      timeoutMs: 420_000,
    }
  )
}

export async function disconnectChatChannel(id: number): Promise<void> {
  return getTransport().call("disconnect_chat_channel", { id })
}

export async function testChatChannel(id: number): Promise<void> {
  return getTransport().call("test_chat_channel", { id })
}

export async function getChatChannelStatus(): Promise<ChannelStatusInfo[]> {
  return getTransport().call("get_chat_channel_status")
}

export async function getChatChannelReadiness(): Promise<
  ChannelReadinessReport[]
> {
  return getTransport().call("get_chat_channel_readiness")
}

export async function quickCheckChatChannel(
  id: number
): Promise<ChannelDiagnostic> {
  return getTransport().call("quick_check_chat_channel", { id })
}

export async function fullLoopChatChannel(
  id: number
): Promise<ChannelDiagnostic> {
  // The full loop drives a probe through the real dispatcher → agent → outbound
  // pipeline; allow generous time for a real agent turn.
  return getTransport().call(
    "full_loop_chat_channel",
    { id },
    { timeoutMs: 180_000 }
  )
}

export async function listChatChannelMessages(params: {
  channelId: number
  limit?: number
  offset?: number
}): Promise<ChatChannelMessageLog[]> {
  return getTransport().call("list_chat_channel_messages", {
    channelId: params.channelId,
    limit: params.limit ?? null,
    offset: params.offset ?? null,
  })
}

export async function getChatCommandPrefix(): Promise<string> {
  return getTransport().call("get_chat_command_prefix")
}

export async function setChatCommandPrefix(prefix: string): Promise<void> {
  return getTransport().call("set_chat_command_prefix", { prefix })
}

export async function getChatEventFilter(): Promise<string[] | null> {
  return getTransport().call("get_chat_event_filter")
}

export async function setChatEventFilter(
  filter: string[] | null
): Promise<void> {
  return getTransport().call("set_chat_event_filter", { filter })
}

export async function getChatEventWebhooks(): Promise<WebhookConfig[]> {
  return getTransport().call("get_chat_event_webhooks")
}

export async function setChatEventWebhooks(
  webhooks: WebhookConfig[]
): Promise<void> {
  return getTransport().call("set_chat_event_webhooks", { webhooks })
}

export async function getChatMessageLanguage(): Promise<string> {
  return getTransport().call("get_chat_message_language")
}

export async function setChatMessageLanguage(language: string): Promise<void> {
  return getTransport().call("set_chat_message_language", { language })
}

export async function getChatNaturalRouterConfig(): Promise<ChatNaturalRouterConfig> {
  return getTransport().call("get_chat_natural_router_config")
}

export async function setChatNaturalRouterConfig(
  config: ChatNaturalRouterConfigInput
): Promise<void> {
  return getTransport().call("set_chat_natural_router_config", { config })
}

export async function saveChatNaturalRouterApiKey(
  token: string
): Promise<void> {
  return getTransport().call("save_chat_natural_router_api_key", { token })
}

export async function deleteChatNaturalRouterApiKey(): Promise<void> {
  return getTransport().call("delete_chat_natural_router_api_key")
}

// ─── WeChat QR Code Auth ───

export type ChatChannelQrStatus =
  | "waiting"
  | "scanned"
  | "connecting"
  | "connected"
  | "expired"
  | "denied"
  | "cancelled"
  | "error"

export interface ChatChannelQrStart {
  sessionId: string
  channelId: number
  channelType: import("./types").ChannelType
  qrContent: string
  expiresAt: string
  status: ChatChannelQrStatus
  retryAfterMs: number
}

export interface ChatChannelQrPoll {
  sessionId: string
  channelId: number
  status: ChatChannelQrStatus
  retryAfterMs: number
  errorCode?: string
}

export async function startChatChannelQr(params: {
  channelId: number
  channelType?: import("./types").ChannelType
  variant?: "feishu" | "lark"
}): Promise<ChatChannelQrStart> {
  return getTransport().call("start_chat_channel_qr", {
    channelId: params.channelId,
    channelType: params.channelType,
    variant: params.variant,
  })
}

export async function pollChatChannelQr(
  sessionId: string,
  verifyCode?: string
): Promise<ChatChannelQrPoll> {
  return getTransport().call(
    "poll_chat_channel_qr",
    { sessionId, verifyCode },
    { timeoutMs: 120_000 }
  )
}

export async function cancelChatChannelQr(
  sessionId: string
): Promise<ChatChannelQrPoll> {
  return getTransport().call("cancel_chat_channel_qr", { sessionId })
}

export async function weixinGetQrcode(): Promise<{
  qrcode_id: string
  qrcode_img_content: string
}> {
  return getTransport().call("weixin_get_qrcode")
}

export async function wecomGetAuthStatus(): Promise<
  import("./types").WecomAuthStatus
> {
  return getTransport().call("wecom_get_auth_status")
}

export async function wecomStartAuth(): Promise<
  import("./types").WecomAuthStart
> {
  // May install @wecom/cli via npm on first use before launching the QR
  // authorization — allow well beyond the default call timeout.
  return getTransport().call("wecom_start_auth", {}, { timeoutMs: 420_000 })
}

export async function weixinCheckQrcode(
  channelId: number,
  qrcode: string,
  verifyCode?: string
): Promise<{
  status: string
}> {
  return getTransport().call("weixin_check_qrcode", {
    channelId,
    qrcode,
    verifyCode,
  })
}

// ---------------------------------------------------------------------------
// Model Providers
// ---------------------------------------------------------------------------

export async function listModelProviders(): Promise<ModelProviderInfo[]> {
  return getTransport().call("list_model_providers")
}

export async function createModelProvider(params: {
  name: string
  apiUrl: string
  apiKey: string
  agentType: string
  model?: string | null
}): Promise<ModelProviderInfo> {
  return getTransport().call("create_model_provider", {
    name: params.name,
    apiUrl: params.apiUrl,
    apiKey: params.apiKey,
    agentType: params.agentType,
    model: params.model ?? null,
  })
}

export async function updateModelProvider(params: {
  id: number
  name?: string | null
  apiUrl?: string | null
  apiKey?: string | null
  agentType?: string | null
  model?: string | null
}): Promise<UpdateModelProviderResult> {
  return getTransport().call("update_model_provider", {
    id: params.id,
    name: params.name ?? null,
    apiUrl: params.apiUrl ?? null,
    apiKey: params.apiKey ?? null,
    agentType: params.agentType ?? null,
    model: params.model ?? null,
  })
}

export async function deleteModelProvider(id: number): Promise<void> {
  return getTransport().call("delete_model_provider", { id })
}

// ─── Delegation settings ───────────────────────────────────────────────

export type AgentConcurrencyEnforcement = "native_and_host" | "host"

export interface AgentConcurrencyInfo {
  agent_type: AgentType
  name: string
  enforcement: AgentConcurrencyEnforcement
}

export interface AgentConcurrencySettings {
  max_concurrent_subagents: number
  agents: AgentConcurrencyInfo[]
}

export async function getAgentConcurrencySettings(): Promise<AgentConcurrencySettings> {
  return getTransport().call("get_agent_concurrency_settings")
}

export async function setAgentConcurrencySettings(
  settings: AgentConcurrencySettings
): Promise<AgentConcurrencySettings> {
  return getTransport().call("set_agent_concurrency_settings", { settings })
}

/** Which surface the effective value of a feature flag came from (mirror of
 *  Rust `DelegationEffectiveSource` / `FeedbackEffectiveSource`). */
export type EffectiveSource =
  | "kill_switch"
  | "org_policy"
  | "user_preference"
  | "migrated"
  | "product_default"

/** Read-only effective state computed from backend policy + user settings
 *  (mirror of Rust `*EffectiveState`). Present in `get_*` responses; ignored
 *  on save. */
export interface EffectiveState {
  enabled: boolean
  source: EffectiveSource
  /** True when a backend emergency kill switch is force-disabling the feature.
   *  The UI must show "disabled by administrator" and not mimic a user
   *  setting. */
  kill_switch_active: boolean
}

export interface DelegationSettings {
  enabled: boolean
  depth_limit: number
  /** Per-parent byte budget (in MB) for the broker's in-memory cache of
   * completed sub-agent result text. `0` = unlimited. */
  completed_cache_max_mb: number
  /** Optional per-agent overrides applied when iyw-claw-mcp spawns a subagent.
   * Keyed by `agent_type`. Missing entries mean "use agent defaults." */
  agent_defaults?: Partial<Record<AgentType, AgentDelegationDefaults>>
  /** Read-only effective state (kill switch / org policy / user / default). */
  effective?: EffectiveState | null
}

/** Number of completed agent processes retained for quick conversation resume.
 * `null` means unlimited while the system has sufficient memory. */
export interface IdleAgentSettings {
  max_idle_connections: number | null
}

export async function getIdleAgentSettings(): Promise<IdleAgentSettings> {
  return getShellTransport().call("get_idle_agent_settings")
}

export async function setIdleAgentSettings(
  settings: IdleAgentSettings
): Promise<IdleAgentSettings> {
  return getShellTransport().call("set_idle_agent_settings", { settings })
}

export async function getDelegationSettings(): Promise<DelegationSettings> {
  return getTransport().call("get_delegation_settings")
}

export async function setDelegationSettings(
  settings: DelegationSettings
): Promise<DelegationSettings> {
  return getTransport().call("set_delegation_settings", { settings })
}

// ─── Live feedback settings + submit ───────────────────────────────────

/** Mirror of Rust `FeedbackSettings`. */
export interface FeedbackSettings {
  enabled: boolean
  /** Read-only effective state (kill switch / org policy / user / default). */
  effective?: EffectiveState | null
}

export async function getFeedbackSettings(): Promise<FeedbackSettings> {
  return getTransport().call("get_feedback_settings")
}

export async function setFeedbackSettings(
  settings: FeedbackSettings
): Promise<FeedbackSettings> {
  return getTransport().call("set_feedback_settings", { settings })
}

// ─── Session config reconcile diagnostics ─────────────────────────────

/** Mirror of Rust `ReconcileDiagnostic` (脱敏：无配置正文/token/key/路径)。 */
export interface SessionConfigReconcileDiagnostic {
  agent: AgentType
  /** "new" 或 "resume"。 */
  kind: "new" | "resume"
  schema_version: number
  controlled_fields: number
  changed: boolean
  fingerprint: string
  duration_ms: number
  error_code: string | null
  occurred_at: string
}

/** Mirror of Rust `SessionConfigReconcileDiagnostics`。 */
export interface SessionConfigReconcileDiagnostics {
  codex: SessionConfigReconcileDiagnostic | null
  claude_code: SessionConfigReconcileDiagnostic | null
  recent: SessionConfigReconcileDiagnostic[]
}

/** 设置页读取最近一次新会话/恢复会话对账时间与结果。 */
export async function getSessionConfigReconcileDiagnostics(): Promise<SessionConfigReconcileDiagnostics> {
  return getTransport().call("get_session_config_reconcile_diagnostics")
}

/**
 * Submit a live-feedback note to a running connection (the `check_user_feedback`
 * steering path). Returns the stored note (it also arrives via the
 * `feedback_submitted` event). Rejects when no turn is in flight — callers
 * detect that with `isNoActiveTurnRejection` and fall back to a normal prompt.
 */
export async function submitSessionFeedback(
  connectionId: string,
  text: string
): Promise<FeedbackItem> {
  return getTransport().call("submit_session_feedback", {
    connectionId,
    text,
  })
}

// ─── Ask-user-question settings ────────────────────────────────────────────

/** Mirror of Rust `QuestionSettings` (default ON). */
export interface QuestionSettings {
  enabled: boolean
}

export async function getQuestionSettings(): Promise<QuestionSettings> {
  return getTransport().call("get_question_settings")
}

export async function setQuestionSettings(
  settings: QuestionSettings
): Promise<QuestionSettings> {
  return getTransport().call("set_question_settings", { settings })
}

// ─── Get-session-info settings ─────────────────────────────────────────────

/** Mirror of Rust `SessionInfoSettings` (default ON). */
export interface SessionInfoSettings {
  enabled: boolean
}

export async function getSessionInfoSettings(): Promise<SessionInfoSettings> {
  return getTransport().call("get_session_info_settings")
}

export async function setSessionInfoSettings(
  settings: SessionInfoSettings
): Promise<SessionInfoSettings> {
  return getTransport().call("set_session_info_settings", { settings })
}

export type TaskArtifactStatus = "available" | "missing" | "inaccessible"
export type TaskArtifactKind = "file" | "directory" | "url"

export interface TaskArtifactInfo {
  id: number
  conversationId: number
  messageId: string | null
  folderId: number
  conversationTitle: string | null
  agentType: AgentType
  path: string
  displayName: string
  kind: TaskArtifactKind
  createdAt: string
  lastCheckedAt: string
  status: TaskArtifactStatus
}

export interface TaskArtifactPage {
  items: TaskArtifactInfo[]
  total: number
  page: number
  pageSize: number
}

export async function listTaskArtifacts(filters: {
  conversationId?: number | null
  messageId?: string | null
  folderId?: number | null
  latestTurnOnly?: boolean
  search?: string | null
  page?: number | null
  pageSize?: number | null
}): Promise<TaskArtifactPage> {
  const page = filters.page ?? 1
  const pageSize = filters.pageSize ?? (filters.latestTurnOnly ? 100 : 50)
  return requestTaskArtifacts(getTransport(), {
    conversationId: filters.conversationId ?? null,
    messageId: filters.messageId ?? null,
    folderId: filters.folderId ?? null,
    latestTurnOnly: filters.latestTurnOnly ?? false,
    search: filters.search ?? null,
    page,
    pageSize,
  })
}

export async function listAllTaskArtifacts(filters: {
  conversationId?: number | null
  messageId?: string | null
  folderId?: number | null
  latestTurnOnly?: boolean
  search?: string | null
}): Promise<TaskArtifactInfo[]> {
  const pageSize = 100
  const first = await listTaskArtifacts({ ...filters, page: 1, pageSize })
  const items = [...first.items]
  const totalPages = Math.ceil(first.total / pageSize)
  for (let page = 2; page <= totalPages; page += 1) {
    const result = await listTaskArtifacts({ ...filters, page, pageSize })
    items.push(...result.items)
  }
  return items
}

export async function deleteTaskArtifacts(
  conversationId: number,
  artifactIds: number[]
): Promise<number> {
  return getTransport().call("delete_task_artifacts", {
    conversationId,
    artifactIds,
  })
}

/** Live probe — opens a transient ACP connection to `agent_type`, reads what
 * it advertises (modes / config_options), and tears down. Used by the
 * delegation-settings UI so the option set on screen matches exactly what
 * iyw-claw-mcp will receive when a subagent is spawned for delegation.
 *
 * Does NOT touch chat-side `selectorsCache` or `localStorage` preferences. */
export async function describeAgentOptions(
  agentType: AgentType,
  workingDir?: string | null
): Promise<AgentOptionsSnapshot> {
  // The backend probe has its own 60s timeout (`ConnectionManager::
  // probe_agent_options`) plus 500ms grace + poll/serialization
  // overhead. The default transport timeout of 60s would race with
  // that and surface "Request timed out" before the backend can
  // return `ProbeTimedOut`. 70s gives the backend a clean margin to
  // produce its structured error.
  return getTransport().call(
    "acp_describe_agent_options",
    {
      agentType,
      workingDir: workingDir ?? null,
    },
    { timeoutMs: 70_000 }
  )
}

// ───────────────────────────────────────────────────────────────────────────
// Backup & restore
// ───────────────────────────────────────────────────────────────────────────

export interface BackupManifestEntry {
  path: string
  size: number
  sha256: string
}

export interface BackupManifest {
  formatVersion: number
  kind: string
  createdAt: string
  appVersion: string
  latestMigration: string
  runtime: string
  includesExternalTranscripts: boolean
  includesSecrets: boolean
  entries: BackupManifestEntry[]
}

export type BackupPhase =
  | "snapshotting"
  | "archiving"
  | "encrypting"
  | "decrypting"
  | "extracting"
  | "verifying"
  | "swapping"
  | "done"
  | "cancelled"
  | "error"

export interface BackupProgress {
  opId: string
  phase: BackupPhase
  processedBytes: number
  totalBytes: number | null
  currentPath?: string | null
  error?: string | null
}

export interface BackupPreview {
  encrypted: boolean
  needsPassphrase: boolean
  manifest?: BackupManifest | null
  compatible: boolean
  rejectReason?: string | null
}

export interface StagedRestore {
  stagingDir: string
  manifest: BackupManifest
  restoredExternalPath?: string | null
  skippedConflicts: string[]
}

/** Where (if anywhere) external agent transcripts are restored. */
export type ExternalRestoreMode =
  | { mode: "skip" }
  | { mode: "side_location" }
  | { mode: "original_locations"; on_conflict: "overwrite" | "skip_existing" }

export interface BackupExportOptions {
  includeExternalTranscripts: boolean
  passphrase?: string | null
}

/**
 * Subscribe to backup/restore progress. Works in both runtimes: the backend
 * emits through the unified event bridge (Tauri webview + WS broadcaster).
 */
export async function listenBackupProgress(
  handler: (event: BackupProgress) => void
): Promise<() => void> {
  return getTransport().subscribe<BackupProgress>("backup://progress", handler)
}

export async function cancelBackup(opId: string): Promise<boolean> {
  return getTransport().call<boolean>("backup_cancel", { opId })
}

/** Desktop export: native save dialog → write the archive to the chosen path. */
export async function exportBackupDesktop(
  opts: BackupExportOptions
): Promise<BackupManifest | null> {
  const { save } = await import("@tauri-apps/plugin-dialog")
  const encrypted = !!opts.passphrase
  const ext = encrypted ? "iyw-clawbak" : "iyw-claw.zip"
  const stamp = new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-")
  const destPath = await save({
    defaultPath: `${APP_NAME}-backup-${stamp}.${ext}`,
    filters: [{ name: `${APP_NAME} 备份`, extensions: [ext] }],
  })
  if (!destPath) return null
  return getTransport().call<BackupManifest>("backup_create", {
    options: {
      includeExternalTranscripts: opts.includeExternalTranscripts,
      passphrase: opts.passphrase ?? null,
    },
    destPath,
  })
}

// Backup create/inspect/stage can legitimately run far longer than the
// default 60s web transport timeout (large archives, encrypted decrypt,
// extract+verify). Use a very generous client bound so the UI doesn't abort
// while the backend is still working (and possibly committing a restore).
const BACKUP_LONG_CALL_TIMEOUT_MS = 60 * 60_000

/** Web export: build server-side, then trigger a browser download via ticket. */
export async function exportBackupWeb(
  opts: BackupExportOptions
): Promise<void> {
  const ticket = await getTransport().call<{ url: string; filename: string }>(
    "backup_create_ticket",
    {
      includeExternalTranscripts: opts.includeExternalTranscripts,
      passphrase: opts.passphrase ?? null,
    },
    { timeoutMs: BACKUP_LONG_CALL_TIMEOUT_MS }
  )
  const a = document.createElement("a")
  a.href = `${window.location.origin}${ticket.url}`
  a.download = ticket.filename
  document.body.appendChild(a)
  a.click()
  a.remove()
}

/** Web restore step 1: upload the archive once; returns an opaque upload id. */
export async function uploadBackupWeb(
  file: File,
  onProgress?: (loaded: number, total: number) => void
): Promise<string> {
  await requireFileUploadCapability()
  return new Promise<string>((resolve, reject) => {
    const token = getIywClawToken()
    const xhr = new XMLHttpRequest()
    xhr.open("POST", `${window.location.origin}/api/backup_upload`)
    xhr.setRequestHeader("Authorization", `Bearer ${token}`)
    if (onProgress) {
      xhr.upload.onprogress = (event) => {
        if (event.lengthComputable) onProgress(event.loaded, event.total)
      }
    }
    xhr.onload = () => {
      if (xhr.status === 401) {
        notifyWebUnauthorized()
        reject(new Error("Unauthorized"))
        return
      }
      if (xhr.status < 200 || xhr.status >= 300) {
        let err: unknown
        try {
          err = JSON.parse(xhr.responseText) as unknown
        } catch {
          err = { code: "network_error", message: `HTTP ${xhr.status}` }
        }
        reject(err)
        return
      }
      try {
        const res = JSON.parse(xhr.responseText) as { uploadId: string }
        resolve(res.uploadId)
      } catch (e) {
        reject(e instanceof Error ? e : new Error(String(e)))
      }
    }
    xhr.onerror = () => reject(new Error("Network error during upload"))
    const form = new FormData()
    form.append("file", file, file.name)
    xhr.send(form)
  })
}

/** Validate a backup (desktop: by path). */
export async function inspectBackupDesktop(
  srcPath: string,
  passphrase?: string | null
): Promise<BackupPreview> {
  return getTransport().call<BackupPreview>("backup_inspect", {
    srcPath,
    passphrase: passphrase ?? null,
  })
}

/** Validate a backup (web: by upload id). */
export async function inspectBackupWeb(
  uploadId: string,
  passphrase?: string | null
): Promise<BackupPreview> {
  return getTransport().call<BackupPreview>(
    "backup_inspect",
    {
      uploadId,
      passphrase: passphrase ?? null,
    },
    { timeoutMs: BACKUP_LONG_CALL_TIMEOUT_MS }
  )
}

/** Stage a restore (desktop: by path). Applied on next app start. */
export async function stageRestoreDesktop(args: {
  srcPath: string
  passphrase?: string | null
  externalMode?: ExternalRestoreMode | null
}): Promise<StagedRestore> {
  return getTransport().call<StagedRestore>("backup_restore_stage", {
    srcPath: args.srcPath,
    passphrase: args.passphrase ?? null,
    externalMode: args.externalMode ?? null,
  })
}

export interface StageRestoreWebResult {
  needsRestart: boolean
  restartDelayMs: number
  staged: StagedRestore
}

/** Stage a restore (web: by upload id). Applied on next server start. */
export async function stageRestoreWeb(args: {
  uploadId: string
  passphrase?: string | null
  externalMode?: ExternalRestoreMode | null
}): Promise<StageRestoreWebResult> {
  return getTransport().call<StageRestoreWebResult>(
    "backup_restore_stage",
    {
      uploadId: args.uploadId,
      passphrase: args.passphrase ?? null,
      externalMode: args.externalMode ?? null,
    },
    { timeoutMs: BACKUP_LONG_CALL_TIMEOUT_MS }
  )
}

export interface ExternalConflict {
  agent: string
  archivePath: string
  targetPath: string
  targetSize?: number | null
}

/** Scan a backup for external transcripts whose live target already exists. */
export async function scanExternalConflictsDesktop(
  srcPath: string,
  passphrase?: string | null
): Promise<ExternalConflict[]> {
  return getTransport().call<ExternalConflict[]>(
    "backup_scan_external_conflicts",
    { srcPath, passphrase: passphrase ?? null }
  )
}

export async function scanExternalConflictsWeb(
  uploadId: string,
  passphrase?: string | null
): Promise<ExternalConflict[]> {
  return getTransport().call<ExternalConflict[]>(
    "backup_scan_external_conflicts",
    { uploadId, passphrase: passphrase ?? null },
    { timeoutMs: BACKUP_LONG_CALL_TIMEOUT_MS }
  )
}

export interface PluginAppLaunch {
  instanceId: string
  conversationId: number
  toolCallId: string
  pluginSlug: string
  pluginVersion: string
  appKey: string
  resourceUri: string
  displayMode: "inline" | "fullscreen"
  launchPayload: unknown
  leaseToken: string
  nonce: string
}

export interface PluginAppResourceCsp {
  wasmUnsafeEval?: boolean
  connectDomains?: string[]
  resourceDomains?: string[]
  frameDomains?: string[]
  baseUriDomains?: string[]
}

export interface PluginAppResourcePermissions {
  camera?: Record<string, never>
  microphone?: Record<string, never>
  geolocation?: Record<string, never>
  clipboardWrite?: Record<string, never>
}

export interface PluginAppResourceMeta {
  csp?: PluginAppResourceCsp
  permissions?: PluginAppResourcePermissions
}

export interface PluginAppOpenResponse {
  launch: PluginAppLaunch
  html: string
  hostVersion: string
  resourceMeta?: PluginAppResourceMeta
}

export async function pluginAppOpen(args: {
  instanceId: string
  conversationId: number
  displayMode?: "inline" | "fullscreen"
}): Promise<PluginAppOpenResponse> {
  return getTransport().call<PluginAppOpenResponse>(
    "plugin_app_open",
    { request: args },
    { timeoutMs: 750_000 }
  )
}

export async function pluginAppMessage(args: {
  instanceId: string
  leaseToken: string
  nonce: string
  method: string
  id?: string | number
  params?: unknown
}): Promise<{
  accepted: boolean
  result?: unknown
  error?: { code: number; message: string }
}> {
  return getTransport().call(
    "plugin_app_message",
    { request: args },
    { timeoutMs: args.method === "tools/call" ? 7_830_000 : 750_000 }
  )
}

export async function pluginAppTeardown(args: {
  instanceId: string
  conversationId: number
}): Promise<void> {
  return getTransport().call("plugin_app_teardown", { request: args })
}
