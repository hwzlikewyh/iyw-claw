import { cn } from "@/lib/utils"

export const avatars = [
  "🦊",
  "🐼",
  "🐳",
  "🐱",
  "🐶",
  "🐸",
  "🦉",
  "🐙",
  "🐯",
  "🐧",
  "🐨",
  "🦁",
]

export function BotAvatar({
  index,
  className,
}: {
  index?: number
  className?: string
}) {
  return (
    <span
      aria-hidden
      className={cn(
        "inline-flex size-5 shrink-0 items-center justify-center rounded-full bg-muted text-sm leading-none",
        className
      )}
    >
      {avatars[index ?? 0] ?? avatars[0]}
    </span>
  )
}
