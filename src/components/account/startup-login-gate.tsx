"use client"

import { useTranslations } from "next-intl"
import { useEffect, useRef, type ReactNode } from "react"

import { AccountLoginPanel } from "@/components/account/account-login-panel"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { OverlayWindowControls } from "@/components/layout/overlay-window-controls"
import { useIywAccount } from "@/contexts/iyw-account-context"

export function StartupLoginGate({ children }: { children: ReactNode }) {
  const t = useTranslations("StartupLogin")
  const { status, error, refreshProfile } = useIywAccount()
  const blocked = status === "login_required"
  const workspaceRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const children = workspaceRef.current?.children ?? []
    for (const child of children) {
      if (blocked) child.setAttribute("inert", "")
      else child.removeAttribute("inert")
    }
  }, [blocked])

  return (
    <>
      <div ref={workspaceRef} inert={blocked ? true : undefined}>
        {status === "error" && (
          <div
            role="status"
            className="m-4 flex flex-wrap items-center gap-3 rounded-lg border p-3 text-sm"
          >
            <span>
              {t("errorTitle")}：{error || t("errorDescription")}
            </span>
            <Button
              size="sm"
              variant="outline"
              onClick={() => void refreshProfile()}
            >
              {t("retry")}
            </Button>
          </div>
        )}
        {children}
      </div>
      {/* The workspace title bar sits inside the inert subtree above, so without
          this the window has no way to be minimized or closed while login is
          pending. */}
      <OverlayWindowControls visible={blocked} />
      <Dialog open={blocked} onOpenChange={() => {}}>
        <DialogContent
          className="max-w-lg gap-0 overflow-y-auto rounded-2xl p-0 shadow-2xl"
          showCloseButton={false}
          onEscapeKeyDown={(event) => event.preventDefault()}
          onPointerDownOutside={(event) => event.preventDefault()}
          onInteractOutside={(event) => event.preventDefault()}
        >
          <>
            <DialogHeader className="border-b bg-muted/15 px-5 py-5 sm:px-6">
              <DialogTitle>{t("title")}</DialogTitle>
              <DialogDescription>{t("description")}</DialogDescription>
            </DialogHeader>
            <div className="min-h-[24rem]">
              <AccountLoginPanel />
            </div>
          </>
        </DialogContent>
      </Dialog>
    </>
  )
}
