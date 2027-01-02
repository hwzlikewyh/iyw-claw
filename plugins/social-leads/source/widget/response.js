// 旧宿主也可能把业务失败包在成功的工具响应里。不展示上游原文，不扫描帖子和评论正文。
function checkPlatformResponse(data) {
  const fault = data?.error
  const codes = [data?.code, data?.status_code, data?.status, data?.http_status, fault?.code,
    fault?.upstream_code, fault?.http_status, fault?.status, fault]
    .filter((value) => typeof value === "string" || typeof value === "number")
    .map((value) => String(value).trim().toUpperCase())
  const has = (...keys) => keys.some((key) => codes.includes(key))
  if (has("402", "QUOTA_REQUIRED", "QUOTA_EXCEEDED", "INSUFFICIENT_QUOTA")) failPage("暂不可用")
  if (data?.unauthorized || has("401", "403", "FORBIDDEN", "UNAUTHORIZED")) failPage("请核对当前账号和数据源授权")
  if (data?.rate_limited || has("429", "RATE_LIMITED")) failPage("平台限制了查询频率，请稍后再试")
  if (has("EXECUTION_UNKNOWN", "RESPONSE_INTERRUPTED") || codes.some((v) => /^5\d\d$/u.test(v))) {
    failPage("平台未完成本次查询，请先核对调用记录")
  }
  if (has("400", "404", "422")) failPage("平台未接受此页查询，请核对原帖或查询条件", false)
  const special = String(data?.code) === "1000" && data.success === true && data.ok === true && String(data.status) === "200"
  const badCode = (v) => v != null && !["0", "200"].includes(String(v))
  if (!data || data.success === false || data.ok === false || data.isError || fault || data.http_error ||
      has("FAILED", "FAILURE", "ERROR") || codes.some((v) => /^4\d\d$/u.test(v)) ||
      badCode(data.status_code) || (!special && badCode(data.code))) {
    failPage("平台未完成本次查询，请核对调用记录")
  }
}

function failPage(message, halt = true) {
  throw Object.assign(Error(message), { halt })
}

if (typeof module !== "undefined") module.exports = checkPlatformResponse
