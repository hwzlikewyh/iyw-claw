"use client"

import { NewFolderDropdown } from "./new-folder-dropdown"
import { useIsMobile } from "@/hooks/use-mobile"
import { useSidebarContext } from "@/contexts/sidebar-context"

export function SidebarProjectActions({
  compact = false,
}: {
  compact?: boolean
}) {
  const mobile = useIsMobile()
  const { isOpen, toggle } = useSidebarContext()
  return (
    <NewFolderDropdown
      showLabel={!compact}
      onOpened={() => {
        if (mobile && isOpen) toggle()
      }}
      buttonClassName={
        compact
          ? "size-9 p-0"
          : "h-8 w-full justify-start gap-2 rounded-md px-3 text-xs"
      }
    />
  )
}
