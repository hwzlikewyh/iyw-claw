"use client"

import { useBrandVisibility } from "@/lib/brand-visibility"
import { Loader2, Settings } from "lucide-react"
import { useTranslations } from "next-intl"
import {
  AccountAvatar,
  balancePoints,
  displayName,
} from "@/components/account/account-profile-panel"
import { Button } from "@/components/ui/button"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { cn } from "@/lib/utils"
import { useSidebarAccount } from "./use-sidebar-account"
import { SidebarAccountActions } from "./sidebar-account-actions"
import { SidebarAccountDialogs } from "./sidebar-account-dialogs"
import { NativeShareButton } from "@/components/native-share/native-share-button"
import type { ReactNode } from "react"

export { normalizeAvatarUrl } from "@/components/account/account-profile-panel"

export function SidebarAccountSettings({
  compact = false,
  renderSettings,
}: {
  compact?: boolean
  renderSettings?: (openSettings: () => void) => ReactNode
}) {
  const t = useTranslations("SidebarAccount")
  const visible = useBrandVisibility()
  const account = useSidebarAccount()
  return (
    <>
      <div
        className={cn(
          "flex min-w-0 items-center gap-1 py-0.5",
          compact && "flex-col"
        )}
      >
        {compact && <NativeShareButton />}
        {renderSettings?.(() => void account.settings())}
        <Popover open={account.open} onOpenChange={account.setOpen}>
          <PopoverTrigger asChild>
            <button
              type="button"
              title={t("dialogTitle")}
              aria-label={t("dialogTitle")}
              className={cn(
                "flex min-w-0 flex-1 items-center gap-1.5 rounded-md p-1 text-left outline-none hover:bg-sidebar-accent focus-visible:ring-2 focus-visible:ring-ring",
                compact &&
                  "relative size-10 flex-none justify-center rounded-xl"
              )}
            >
              <AccountAvatar
                profile={account.profile}
                className={compact ? "size-8 shrink-0" : "size-7 shrink-0"}
              />
              {compact && account.profile?.logged_in && (
                <span
                  className="absolute right-0.5 bottom-1 size-2.5 rounded-full border-2 border-background bg-emerald-600"
                  aria-hidden
                />
              )}
              {!compact && <AccountTriggerText account={account} />}
            </button>
          </PopoverTrigger>
          <PopoverContent
            side={compact ? "right" : "top"}
            align={compact ? "end" : "start"}
            sideOffset={10}
            collisionPadding={8}
            onCloseAutoFocus={(event) => {
              if (account.dialog !== null) event.preventDefault()
            }}
            className="w-[21rem] max-w-[calc(100vw-1rem)] max-h-[var(--radix-popover-content-available-height)] gap-0 overflow-y-auto rounded-2xl border border-border/80 p-0 shadow-xl"
          >
            {account.error && account.profile?.logged_in && (
              <p
                role="alert"
                className="break-words border-b p-3 text-xs text-destructive"
              >
                {account.error}
              </p>
            )}
            {account.profile?.logged_in ? (
              <SidebarAccountActions
                profile={account.profile}
                pending={account.actionLoading}
                refreshing={account.refreshing}
                onRefresh={() => void account.refresh()}
                onLogout={() => account.showDialog("logout")}
                onManage={() => account.showDialog("manager")}
                onProfile={() => account.showDialog("profile")}
                onClose={() => account.setOpen(false)}
              />
            ) : (
              <AccountUnavailable account={account} />
            )}
          </PopoverContent>
        </Popover>
        {!compact && <NativeShareButton />}
        {!renderSettings && visible("settings") && (
          <Button
            variant="ghost"
            size="icon"
            className="size-7 shrink-0 rounded-md text-muted-foreground"
            title={t("openSettings")}
            aria-label={t("openSettings")}
            onClick={() => void account.settings()}
          >
            <Settings className="size-3.5" />
          </Button>
        )}
      </div>
      <SidebarAccountDialogs account={account} />
    </>
  )
}

function AccountTriggerText({
  account,
}: {
  account: ReturnType<typeof useSidebarAccount>
}) {
  const t = useTranslations("SidebarAccount")
  return (
    <>
      <span className="min-w-0 flex-1">
        <span className="block break-all text-xs font-semibold leading-4">
          {account.status === "checking"
            ? t("loading")
            : displayName(account.profile, t("notSignedIn"))}
        </span>
        <span className="block break-all text-[0.6875rem] leading-4 text-muted-foreground">
          {account.profile?.logged_in
            ? balancePoints(account.profile, t("balanceUnknown"))
            : t("clickToOpen")}
        </span>
      </span>
    </>
  )
}

function AccountUnavailable({
  account,
}: {
  account: ReturnType<typeof useSidebarAccount>
}) {
  const t = useTranslations("SidebarAccount")
  const td = useTranslations("SidebarDesign")
  return (
    <div className="grid gap-3 p-4">
      <div className="flex items-center gap-2 text-sm">
        {account.status === "checking" && (
          <Loader2 className="size-4 animate-spin" />
        )}
        {t(account.status === "checking" ? "loading" : "notSignedIn")}
      </div>
      {account.error && (
        <p role="alert" className="break-words text-xs text-destructive">
          {account.error}
        </p>
      )}
      <Button
        size="sm"
        disabled={account.status === "checking"}
        onClick={() =>
          account.status === "error"
            ? void account.refresh()
            : account.showDialog("login")
        }
      >
        {account.status === "error" ? td("retry") : t("signIn")}
      </Button>
      <Button
        variant="ghost"
        size="sm"
        onClick={() => account.showDialog("manager")}
      >
        {td("sessions")}
      </Button>
    </div>
  )
}
