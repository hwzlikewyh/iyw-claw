import "@testing-library/jest-dom/vitest"

import { fireEvent, render, screen, waitFor } from "@testing-library/react"
import { beforeEach, describe, expect, it, vi } from "vitest"

import { UserMemorySettings } from "./user-memory-settings"

const { getUserMemorySettings, updateUserMemorySettings } = vi.hoisted(() => ({
  getUserMemorySettings: vi.fn(),
  updateUserMemorySettings: vi.fn(),
}))

vi.mock("@/contexts/iyw-account-context", () => ({
  useOptionalIywAccount: () => null,
}))
vi.mock("next-intl", () => ({
  useTranslations:
    () => (key: string, values?: Record<string, string | number>) =>
      values ? `${key}:${JSON.stringify(values)}` : key,
}))

vi.mock("sonner", () => ({
  toast: {
    error: vi.fn(),
    success: vi.fn(),
  },
}))

vi.mock("@/lib/api", () => ({
  getUserMemorySettings,
  updateUserMemorySettings,
}))

vi.mock("@/lib/transport", () => ({
  getTransport: () => ({
    call: async (command: string) => {
      if (command === "account_memory")
        return { state: "signed_out", locked: false, version: "", count: 0 }
      if (command === "get_memory_effectiveness")
        return { reviewed: 0, used: 0 }
      if (command === "list_user_memory_entries")
        return { entries: [], total: 0 }
      if (command === "get_user_memory_reconciliation")
        return { files: [], recoverySources: [], mode: "healthy", warnings: [] }
      throw new Error(command)
    },
  }),
}))

function documentSnapshot(id: string, content: string) {
  const fileName = "user-" + id + ".md"
  return {
    id,
    fileName,
    path: "D:\\iyw-data\\" + fileName,
    content,
    etag: id + "-etag",
    enabled: true,
    readonly: false,
    readable: true,
  }
}

const settingsSnapshot = {
  enabled: true,
  agentWriteEnabled: true,
  inheritToSubagents: true,
  perAgent: { claude_code: true, codex: true },
  documents: {
    memory: documentSnapshot("memory", "Durable preference"),
    profile: documentSnapshot("profile", "User profile"),
    soul: documentSnapshot("soul", "User values"),
  },
  revision: "revision-1",
  staleRunningSessions: 0,
}

async function openSource() {
  render(<UserMemorySettings />)
  fireEvent.click(await screen.findByRole("button", { name: "map.sourceView" }))
}

describe("UserMemorySettings", () => {
  beforeEach(() => {
    vi.clearAllMocks()
    getUserMemorySettings.mockResolvedValue(settingsSnapshot)
    updateUserMemorySettings.mockResolvedValue({
      settings: {
        ...settingsSnapshot,
        documents: {
          ...settingsSnapshot.documents,
          memory: {
            ...settingsSnapshot.documents.memory,
            content: "Updated preference",
            etag: "memory-etag-2",
          },
        },
        revision: "revision-2",
        staleRunningSessions: 2,
      },
      affectedRunningSessions: 2,
    })
  })

  it("loads document content and resolved paths from the settings snapshot", async () => {
    await openSource()

    expect(await screen.findByDisplayValue("Durable preference")).toBeVisible()
    expect(screen.getByText(/D:\\iyw-data\\user-memory\.md/)).toBeVisible()
  })

  it("shows new-conversation state even when memory is globally disabled", async () => {
    getUserMemorySettings.mockResolvedValueOnce({
      ...settingsSnapshot,
      enabled: false,
      staleRunningSessions: 2,
    })

    render(<UserMemorySettings />)

    expect(
      await screen.findByText('status.newConversationRequired:{"count":2}')
    ).toBeVisible()
    expect(screen.getByText("status.disabled")).toBeVisible()
  })

  it("does not expose an editor when the initial settings load fails", async () => {
    getUserMemorySettings.mockRejectedValueOnce(
      new Error("User memory backend unavailable")
    )

    render(<UserMemorySettings />)

    const alert = await screen.findByRole("alert")
    expect(alert).toHaveTextContent("User memory backend unavailable")
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument()
    expect(screen.getByRole("button", { name: "reload" })).toBeVisible()
  })

  it("saves a changed document with revision and etag guards", async () => {
    await openSource()

    const editor = await screen.findByDisplayValue("Durable preference")
    fireEvent.change(editor, { target: { value: "Updated preference" } })
    fireEvent.click(screen.getByRole("button", { name: "save" }))

    await waitFor(() =>
      expect(updateUserMemorySettings).toHaveBeenCalledWith({
        expectedRevision: "revision-1",
        documents: {
          memory: {
            content: "Updated preference",
            expectedEtag: "memory-etag",
          },
        },
      })
    )
    expect(
      await screen.findByText('status.newConversationRequired:{"count":2}')
    ).toBeVisible()
  })

  it("preserves unsaved drafts while switching documents", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false)
    await openSource()

    const memoryEditor = await screen.findByDisplayValue("Durable preference")
    fireEvent.change(memoryEditor, {
      target: { value: "Unsaved memory draft" },
    })
    fireEvent.mouseDown(
      screen.getByRole("tab", { name: /documents\.profile\.label/ })
    )

    expect(await screen.findByDisplayValue("User profile")).toBeVisible()
    fireEvent.mouseDown(
      screen.getByRole("tab", { name: /documents\.memory\.label/ })
    )
    expect(screen.getByDisplayValue("Unsaved memory draft")).toBeVisible()
    expect(confirm).not.toHaveBeenCalled()
  })

  it("saves only changed policy, document, and agent switches", async () => {
    render(<UserMemorySettings />)
    fireEvent.click(await screen.findByText("policy.access"))
    for (const name of [
      "policy.agentWriteEnabled",
      "policy.inheritToSubagents",
      /policy\.documentToggle.*documents\.profile\.label/,
      /policy\.agentToggle.*星河/,
      "policy.enabled",
    ])
      fireEvent.click(screen.getByRole("switch", { name }))
    fireEvent.click(screen.getByRole("button", { name: "save" }))

    await waitFor(() =>
      expect(updateUserMemorySettings).toHaveBeenCalledWith({
        expectedRevision: "revision-1",
        enabled: false,
        agentWriteEnabled: false,
        inheritToSubagents: false,
        perAgent: { codex: false },
        documents: {
          profile: { enabled: false },
        },
      })
    )
  })

  it("keeps the local draft when a concurrent update causes a conflict", async () => {
    updateUserMemorySettings.mockRejectedValueOnce({
      code: "conflict",
      message: "User memory settings changed; reload before saving",
    })
    await openSource()

    const editor = await screen.findByDisplayValue("Durable preference")
    fireEvent.change(editor, { target: { value: "Keep this local draft" } })
    fireEvent.click(screen.getByRole("button", { name: "save" }))

    expect(await screen.findByRole("alert")).toHaveTextContent("saveConflict")
    expect(screen.getByDisplayValue("Keep this local draft")).toBeVisible()
  })

  it("does not reload over an unsaved draft without confirmation", async () => {
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false)
    await openSource()

    const editor = await screen.findByDisplayValue("Durable preference")
    fireEvent.change(editor, { target: { value: "Keep before reload" } })
    fireEvent.click(screen.getByRole("button", { name: "reload" }))

    await waitFor(() => expect(confirm).toHaveBeenCalledOnce())
    expect(getUserMemorySettings).toHaveBeenCalledOnce()
    expect(screen.getByDisplayValue("Keep before reload")).toBeVisible()
  })

  it("locks whole-document editing for memory documents with entry markers", async () => {
    getUserMemorySettings.mockResolvedValueOnce({
      ...settingsSnapshot,
      documents: {
        ...settingsSnapshot.documents,
        memory: {
          ...settingsSnapshot.documents.memory,
          content:
            "- [2026-08-01T00:00:00Z] [codex] Durable preference <!-- iyw-memory-abcdef0123456789abcdef -->\n- [2026-08-01T00:00:00Z] [codex] Another fact <!-- iyw-memory-0123456789abcdef0123 -->",
          etag: "memory-etag-markers",
        },
      },
    })

    await openSource()

    expect(await screen.findByText("markerProtectedHint")).toBeVisible()
    expect(screen.getByText("markerProtected")).toBeVisible()
    expect(screen.getByRole("textbox")).toBeDisabled()
  })

  it("keeps the editor unlocked for documents without entry markers", async () => {
    await openSource()

    const editor = await screen.findByDisplayValue("Durable preference")
    expect(editor).toBeEnabled()
    expect(screen.queryByText("markerProtectedHint")).not.toBeInTheDocument()
  })

  it("surfaces availability diagnostics instead of showing active", async () => {
    getUserMemorySettings.mockResolvedValueOnce({
      ...settingsSnapshot,
      availability: {
        available: false,
        reason: "root_unavailable",
        detail: "Memory root unavailable",
      },
    })

    render(<UserMemorySettings />)

    expect(await screen.findByText("status.unavailable")).toBeVisible()
    expect(screen.getByText("Memory root unavailable")).toBeVisible()
    expect(screen.queryByText("status.active")).not.toBeInTheDocument()
  })

  it("surfaces companion health diagnostics instead of showing active", async () => {
    getUserMemorySettings.mockResolvedValueOnce({
      ...settingsSnapshot,
      companionHealth: {
        status: "missing",
        reason: "binary_missing",
        expectedVersion: "1.0.0",
        advertisedTools: [],
        detail: "Companion binary not found",
      },
    })

    render(<UserMemorySettings />)

    expect(await screen.findByText("status.companionUnavailable")).toBeVisible()
    expect(screen.getByText("Companion binary not found")).toBeVisible()
    expect(screen.queryByText("status.active")).not.toBeInTheDocument()
  })
})
