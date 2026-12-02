/** 仅接受已登记的附件引用，避免把任意自定义地址当成文件。 */
export function fusionFileId(uri: string): string | null {
  return (
    /^fusion-file:(iyw-(?:file|image)-v1-[a-f0-9]{64}\.[a-f0-9]{64}\.[a-z0-9]{1,16})$/.exec(
      uri
    )?.[1] ?? null
  )
}
