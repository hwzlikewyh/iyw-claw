"use client"

import type { ReactNode } from "react"
import { usePlatform } from "@/hooks/use-platform"
import { useIsMobile } from "@/hooks/use-mobile"
import { cn } from "@/lib/utils"
import { WindowControls } from "./window-controls"

interface AppTitleBarProps {
  left?: ReactNode
  center?: ReactNode
  right?: ReactNode
  className?: string
  rowClassName?: string
  draggable?: boolean
  showWindowControls?: boolean
}

export function AppTitleBar({
  left,
  center,
  right,
  className,
  rowClassName,
  draggable = true,
  showWindowControls = true,
}: AppTitleBarProps) {
  const { isMac, isWindows, isLinux } = usePlatform()
  const isMobile = useIsMobile()
  const isDesktopRuntime =
    typeof window !== "undefined" && "__TAURI_INTERNALS__" in window
  const hasDesktopWindowChrome = showWindowControls && isDesktopRuntime
  // Windows and Linux both render custom controls on the right (macOS keeps
  // native traffic lights on the left via the overlay title bar).
  const usesRightControls = (isWindows || isLinux) && hasDesktopWindowChrome

  const rowPadding = cn(
    "px-3",
    isMac && hasDesktopWindowChrome && "pl-[92px]",
    usesRightControls && "pr-[138px]"
  )

  return (
    <div
      className={cn(
        "relative shrink-0 border-b bg-muted/70 select-none",
        isMobile ? "h-11" : "h-8",
        className
      )}
    >
      <div
        {...(draggable ? { "data-tauri-drag-region": true } : {})}
        className={cn(
          "absolute inset-0",
          draggable && "[-webkit-app-region:drag]"
        )}
      />

      <div
        {...(draggable ? { "data-tauri-drag-region": true } : {})}
        className={cn(
          "relative z-10 flex h-full items-center",
          "[&_button]:[-webkit-app-region:no-drag]",
          rowPadding,
          rowClassName
        )}
      >
        <div className="min-w-0 flex-1">{left}</div>
        {right ? (
          <div
            className={cn(
              "ml-auto shrink-0",
              // WebView2 会把按钮之间和上下的空隙也当成标题栏，整个工具区都要排除。
              isWindows && hasDesktopWindowChrome
                ? "flex items-center self-stretch pr-4 [-webkit-app-region:no-drag]"
                : usesRightControls && "mr-4"
            )}
          >
            {right}
          </div>
        ) : null}
      </div>

      {center ? (
        <div className="pointer-events-none absolute inset-0 z-20 flex items-center justify-center">
          <div>{center}</div>
        </div>
      ) : null}

      {usesRightControls ? (
        <div className="absolute right-0 top-0 z-30">
          <WindowControls />
        </div>
      ) : null}
    </div>
  )
}
