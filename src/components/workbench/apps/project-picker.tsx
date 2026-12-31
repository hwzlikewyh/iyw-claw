"use client"

import { useEffect, useRef, useState, type FormEvent } from "react"
import { Loader2 } from "lucide-react"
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
import { createProject } from "./project"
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
  const { scope, openEntry } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  const [parent, setParent] = useState("")
  const { current, run, error } = useProjectOperation(setBusy)
  const pick = () =>
    run(async () => {
      const paths = await openFileDialog({
        directory: true,
        multiple: false,
        title: t("pick"),
      })
      const path = Array.isArray(paths) ? paths[0] : paths
      if (path && current()) setParent(path)
    })
  function submit(event: FormEvent) {
    event.preventDefault()
    void run(async () => {
      const item =
        existing ??
        (await createProject({ scope, entry, parent, name, current }))
      if (current()) await openEntry(item)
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
    <div className="flex justify-end gap-2 border-t pt-4">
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
    <form onSubmit={submit}>
      <fieldset disabled={busy} className="min-w-0 space-y-4">
        <Creators entry={entry} select={select} />
        <ProjectFields
          name={name}
          setName={setName}
          existing={existing}
          parent={parent}
          pick={pick}
        />
        <p className="text-xs leading-5 text-muted-foreground">
          {t(existing ? "same" : "pickHint")}
        </p>
        {error && (
          <p role="alert" className="text-xs break-words text-destructive">
            {error}
          </p>
        )}
        <CreateActions
          busy={busy}
          existing={!!existing}
          disabled={!name.trim() || (!parent && !existing)}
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
        className="flex items-center justify-between gap-3 text-sm text-muted-foreground"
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
        className="max-h-[90dvh] max-w-[37rem] gap-5 overflow-y-auto rounded-2xl"
      >
        <DialogHeader>
          <DialogTitle>{t("projectTitle")}</DialogTitle>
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
