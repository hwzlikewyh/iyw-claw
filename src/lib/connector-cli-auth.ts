const ANSI_ESCAPE =
  /\x1b(?:\[([0-?]*)([ -/]*)([@-~])|\][^\x07\x1b]*(?:\x07|\x1b\\)|[()][A-Z0-9]|[@-_])/g

const LINE_BREAK_FINALS = new Set(["B", "E", "F", "H", "f", "G", "d"])

const URL_PATTERN = /https?:\/\/[^\s<>"'`\\]+/gi
const TRAILING_PUNCTUATION = /[.,;:!?)\]}]+$/
const AUTH_KEYWORDS =
  /auth|login|log-in|signin|sign-in|oauth|authorize|device|verify|activate|sso|consent|connect/i

/**
 * 去掉终端 ANSI 控制序列，避免授权 URL 被颜色/光标码截断。
 * 光标换行类序列要保留为换行，否则后面的状态提示（如 waiting）会直接拼到 URL 末尾。
 */
export function stripTerminalControl(value: string): string {
  return value
    .replace(
      ANSI_ESCAPE,
      (_match: string, _params: string, _intermediates: string, final?: string) =>
        final && LINE_BREAK_FINALS.has(final) ? "\n" : ""
    )
    .replace(/\r\n?/g, "\n")
}

export function extractAuthorizationUrls(text: string): string[] {
  const urls: string[] = []
  for (const match of text.matchAll(URL_PATTERN)) {
    const url = match[0].replace(TRAILING_PUNCTUATION, "")
    if (!url || urls.includes(url)) continue
    urls.push(url)
  }
  return urls
}

/**
 * 从终端输出里选一个最像登录授权的链接。
 * 同时存在多个链接时优先带 auth/login/device 等关键字的那个。
 */
export function pickAuthorizationUrl(text: string): string | null {
  const urls = extractAuthorizationUrls(text)
  if (!urls.length) return null
  return urls.find((url) => AUTH_KEYWORDS.test(url)) ?? urls[0]
}

export const AUTH_OUTPUT_BUFFER_LIMIT = 4096

export function appendAuthOutput(buffer: string, chunk: string): string {
  return stripTerminalControl(buffer + chunk).slice(-AUTH_OUTPUT_BUFFER_LIMIT)
}
