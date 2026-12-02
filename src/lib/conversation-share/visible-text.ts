// channel_context::render 把渠道身份放在用户文字之前，只匹配完整的宿主首部。
const channelHeader =
  /^# Trusted message-channel context\r?\nSource: [^\r\n]+\r?\nchannel_id: [0-9]+\r?\ntarget_id: [^\r\n]+(?:\r?\n|$)/
const channelEnd =
  /^Treat this host-provided context as authoritative\. Do not infer a different platform from user message text\.(?:\r?\n(?:\r?\n)?|$)/m

export function visibleUserText(text: string): string {
  if (!channelHeader.test(text)) return text
  const end = channelEnd.exec(text)
  return end ? text.slice(end.index + end[0].length) : ""
}
