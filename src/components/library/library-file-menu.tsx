"use client"

import {
  Download,
  Eye,
  FileCog,
  FolderInput,
  Info,
  MoreHorizontal,
  Pencil,
  RefreshCw,
  Scissors,
  Trash2,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import type { LibraryFile } from "@/lib/knowledge-library"
import type { KnowledgeCategory } from "@/lib/cloud-knowledge"
import { isDesktop, openUrl } from "@/lib/platform"

export type LibraryFileAction =
  | "view"
  | "details"
  | "rename"
  | "move"
  | "refresh"
  | "download"
  | "delete"
  | "points"

export interface LibraryFileMenuProps {
  file: LibraryFile
  category: KnowledgeCategory
  onAction: (action: LibraryFileAction, file: LibraryFile) => void
}

export function LibraryFileMenu({
  file,
  category,
  onAction,
}: LibraryFileMenuProps) {
  const t = useTranslations("Library")
  const item = (
    action: LibraryFileAction,
    icon: React.ReactNode,
    label: string,
    destructive = false
  ) => (
    <DropdownMenuItem
      key={action}
      variant={destructive ? "destructive" : "default"}
      onSelect={() => onAction(action, file)}
    >
      {icon}
      {label}
    </DropdownMenuItem>
  )
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={t("moreActions")}
          onClick={(event) => event.stopPropagation()}
        >
          <MoreHorizontal className="size-4" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-44">
        {item("view", <Eye />, t("viewDocument"))}
        <DesignMenuItem file={file} category={category} />
        {item("details", <Info />, t("details"))}
        {item("points", <Scissors />, t("sliceManagement"))}
        <DropdownMenuSeparator />
        {item("rename", <Pencil />, t("rename"))}
        {item("move", <FolderInput />, t("moveTo"))}
        {item("refresh", <RefreshCw />, t("refreshStatus"))}
        {item("download", <Download />, t("download"))}
        {item("delete", <Trash2 />, t("delete"), true)}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function DesignMenuItem({
  file,
  category,
}: Pick<LibraryFileMenuProps, "file" | "category">) {
  const t = useTranslations("Library")
  const params = new URLSearchParams({
    agent_id: "1",
    category: String(category),
    file_id: file.fileId,
    file_name: file.fileName,
  })
  const url = `https://ai.iyw.cn/#/agent_new?${params}`
  const label = (
    <>
      <FileCog />
      {t("designParse")}
    </>
  )
  if (isDesktop()) {
    return (
      <DropdownMenuItem
        onSelect={() =>
          void openUrl(url).catch(() => toast.error(t("designOpenFailed")))
        }
      >
        {label}
      </DropdownMenuItem>
    )
  }
  return (
    <DropdownMenuItem asChild>
      <a href={url} target="_blank" rel="noopener noreferrer">
        {label}
      </a>
    </DropdownMenuItem>
  )
}
