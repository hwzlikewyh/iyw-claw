"use client"

import {
  cloneElement,
  isValidElement,
  useMemo,
  type ComponentProps,
  type ReactElement,
} from "react"
import { MessageResponse } from "@/components/ai-elements/message"
import { SharedUserText } from "./shared-user-text"

function ReadOnlyLink({ href, children }: ComponentProps<"a">) {
  if (
    href &&
    ["#share-tool", "#share-tool-done", "#share-tool-error"].includes(href)
  ) {
    return (
      <span className="inline-flex items-center gap-2 text-sm text-muted-foreground">
        <span>{children}</span>
        <small>
          {href === "#share-tool-error"
            ? "失败"
            : href === "#share-tool-done"
              ? "已完成"
              : "工具调用"}
        </small>
      </span>
    )
  }
  if (!href || !/^(https?:|mailto:|tel:)/i.test(href))
    return <span>{children}</span>
  return (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      className="text-primary underline"
    >
      {children}
    </a>
  )
}

function ReadOnlyImage({ alt }: ComponentProps<"img">) {
  return (
    <span className="text-muted-foreground">
      {alt || "图片未包含在本次分享中"}
    </span>
  )
}

function ReadOnlyPre({ children, ...props }: ComponentProps<"pre">) {
  // 保留现有 Streamdown 高亮和代码操作，不启用本地路径导航。
  if (isValidElement(children))
    return cloneElement(children as ReactElement<Record<string, unknown>>, {
      "data-block": "true",
    })
  return <pre {...props}>{children}</pre>
}

export function ShareMessageText({
  text,
  user,
}: {
  text: string
  user: boolean
}) {
  const components = useMemo(
    () => ({ a: ReadOnlyLink, img: ReadOnlyImage, pre: ReadOnlyPre }),
    []
  )
  if (user) return <SharedUserText text={text} />
  const timing = /^\[(\d+)\]\(#share-duration\)$/.exec(text)
  if (timing) {
    const seconds = Math.max(1, Math.round(Number(timing[1]) / 1000))
    const minutes = Math.floor(seconds / 60)
    return (
      <span className="text-xs text-muted-foreground">
        回复结束{" "}
        {minutes ? `${minutes} 分钟 ${seconds % 60} 秒` : `${seconds} 秒`}
      </span>
    )
  }
  return (
    <MessageResponse readOnly components={components} softBreaks={user}>
      {text}
    </MessageResponse>
  )
}
