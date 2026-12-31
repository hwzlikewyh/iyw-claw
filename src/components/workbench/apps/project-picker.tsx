"use client"

import { useEffect, useRef, useState, type FormEvent } from "react"
import { FolderPlus, Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Creators, ProjectFields } from "./project-fields"
import { ExistingProjects } from "./existing-projects"
import { useProjectActions } from "@/components/layout/use-new-project"
import { openFileDialog } from "@/lib/platform"
import { getTransport } from "@/lib/transport"
import { toErrorMessage } from "@/lib/app-error"
import { matchingProject, type AppEntry } from "./entries"
import { createProject, validProjectName } from "./project"
import { parentFsPath } from "@/lib/path-utils"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import { GoToMarket } from "./settings"
import { useWorkbenchApps } from "./provider"

function useProjectOperation(setBusy: (busy: boolean) => void) {
  const [error, setError] = useState("")
  const mounted = useRef(false)
  const running = useRef(false)
  const [backend] = useState(getTransport)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  const current = () => mounted.current && backend === getTransport()
  async function run(fn: () => Promise<void>) {
    if (running.current || !current()) return
    running.current = true
    setBusy(true)
    setError("")
    try {
      await fn()
    } catch (cause) {
      if (current()) setError(toErrorMessage(cause))
    } finally {
      running.current = false
      setBusy(false)
    }
  }

  return { current, run, error }
}

function useCreation(
  entry: AppEntry,
  existing: AppEntry | undefined,
  form: { name: string; setBusy: (busy: boolean) => void }
) {
  const { name, setBusy } = form
  const { scope, openEntry, preferences, entries } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  const [selectedParent, setParent] = useState("")
  const recent = [...entries.values()].find(
    (item) => item.project?.appId === entry.id
  )
  const folder = useAppWorkspaceStore((s) =>
    s.allFolders.find((item) => item.id === recent?.project?.folderId)
  )
  const parent = selectedParent || (folder && parentFsPath(folder.path)) || ""
  const { current, run, error } = useProjectOperation(setBusy)
  const pick = () =>
    run(async () => {
      const paths = await openFileDialog({
        directory: true,
        multiple: false,
        title: t("pick"),
        defaultPath: parent || undefined,
      })
      const path = Array.isArray(paths) ? paths[0] : paths
      if (path && current()) setParent(path)
    })
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const pin = new FormData(event.currentTarget).has("rail")
    void run(async () => {
      const item =
        existing ??
        (await createProject({ scope, entry, parent, name, current }))
      if (!current()) return
      if (
        pin &&
        !preferences.pins.some(
          (p) => p.id === item.id && p.placement === "rail"
        )
      )
        preferences.place(item.id, "rail")
      await openEntry(item)
    })
  }
  return { parent, error, pick, submit }
}

function CreateActions({
  busy,
  existing,
  disabled,
}: {
  busy: boolean
  existing: boolean
  disabled: boolean
}) {
  const t = useTranslations("WorkbenchApps")
  const { setDialog } = useWorkbenchApps()
  return (
    <div className="mt-5 flex flex-wrap items-center gap-2 [&_button]:rounded-[9px] [&_button]:px-4 [&_button]:text-[13px]">
      <label className="mr-auto flex cursor-pointer items-center gap-2 text-[13px]">
        <input
          type="checkbox"
          name="rail"
          className="size-[15px] accent-primary"
        />
        {t("pinAfter")}
      </label>
      <Button type="button" variant="outline" onClick={() => setDialog(null)}>
        {t("cancel")}
      </Button>
      <Button type="submit" disabled={disabled}>
        {busy && <Loader2 className="animate-spin" />}
        {t(busy ? "creating" : existing ? "resume" : "start")}
      </Button>
    </div>
  )
}

type ProjectFormProps = {
  busy: boolean
  setBusy: (busy: boolean) => void
  entry: AppEntry
  select: (id: string) => void
}

function ProjectForm({ entry, select, busy, setBusy }: ProjectFormProps) {
  const t = useTranslations("WorkbenchApps")
  const { entries } = useWorkbenchApps()
  const [name, setName] = useState("")
  const projects = [...entries.values()].flatMap((item) =>
    item.project ? [item.project] : []
  )
  const match = matchingProject(projects, entry.id, name)
  const existing =
    match && [...entries.values()].find((item) => item.project === match)
  const { error, submit, pick, parent } = useCreation(entry, existing, {
    name,
    setBusy,
  })
  return (
    <form onSubmit={submit} className="px-4 py-5 sm:px-6">
      <fieldset disabled={busy} className="min-w-0">
        <div className="grid min-w-0 items-center gap-x-3 gap-y-3 text-[13px] sm:grid-cols-[76px_minmax(0,1fr)] sm:gap-y-4">
          <span>{t("createWith")}</span>
          <Creators entry={entry} select={select} />
          <ProjectFields
            name={name}
            setName={setName}
            existing={existing}
            parent={parent}
            pick={pick}
          />
        </div>
        {error && (
          <p role="alert" className="text-xs break-words text-destructive">
            {error}
          </p>
        )}
        <CreateActions
          busy={busy}
          existing={!!existing}
          disabled={
            busy || (!existing && (!parent || !validProjectName(name.trim())))
          }
        />
      </fieldset>
    </form>
  )
}

function NoCreators() {
  const { catalog } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  return (
    catalog.allowed && (
      <div
        className="flex items-center justify-between gap-3 px-6 py-5 text-sm text-muted-foreground"
        role="status"
      >
        {t(
          catalog.loading ? "loading" : catalog.failed ? "failed" : "noCreators"
        )}
        {!catalog.loading && <GoToMarket />}
      </div>
    )
  )
}

export function ProjectPicker({ defaultId }: { defaultId?: string }) {
  const t = useTranslations("WorkbenchApps")
  const { catalog, preferences, setDialog } = useWorkbenchApps()
  const [busy, setBusy] = useState(false)
  const { pending } = useProjectActions()
  const locked = busy || pending
  const [id, select] = useState(defaultId ?? preferences.lastCreator)
  const creators = catalog.apps.filter((item) => item.mode === "project")
  const entry = creators.find((item) => item.id === id) ?? creators[0]
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !locked) setDialog(null)
      }}
    >
      <DialogContent
        showCloseButton={!locked}
        className="max-h-[94dvh] max-w-[min(570px,calc(100vw-26px))] gap-0 overflow-y-auto rounded-[18px] p-0 sm:max-w-[570px]"
      >
        <DialogHeader className="px-4 pt-5 sm:px-6">
          <DialogTitle className="flex items-center gap-2.5 text-lg font-semibold">
            <FolderPlus className="size-[22px] text-primary" />
            {t("projectTitle")}
          </DialogTitle>
          <DialogDescription className="sr-only">
            {t("pickHint")}
          </DialogDescription>
        </DialogHeader>
        {entry ? (
          <ProjectForm
            entry={entry}
            select={select}
            busy={locked}
            setBusy={setBusy}
          />
        ) : (
          <NoCreators />
        )}
        <ExistingProjects busy={busy} />
      </DialogContent>
    </Dialog>
  )
}
