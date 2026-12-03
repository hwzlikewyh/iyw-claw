const FILE_URI =
  /fusion-file:(iyw-(?:file|image)-v1-[a-f0-9]{64}\.[a-f0-9]{64}\.[a-z0-9]{1,16})/
const EXACT_FILE_URI = new RegExp(`^${FILE_URI.source}$`)
// 旧记录可能把地址紧接在正文后面。排除普通 URL 的路径和查询参数。
const BARE_FILE_URI = new RegExp(
  `(?<![/#?=&%])${FILE_URI.source}(?![a-zA-Z0-9_/%?#=-]|\\.[a-zA-Z0-9])`,
  "g"
)

/** 仅接受已登记的附件引用，避免把任意自定义地址当成文件。 */
export function fusionFileId(uri: string): string | null {
  return EXACT_FILE_URI.exec(uri)?.[1] ?? null
}

export function findBareFusionFiles(text: string) {
  return text.matchAll(BARE_FILE_URI)
}
