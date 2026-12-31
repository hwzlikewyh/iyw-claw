#[path = "social_queries.rs"]
mod queries;
use super::{RemoteAccount, RemoteContext, RemoteGateway};
use queries::{arguments, member};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

const UNAVAILABLE: &str = "当前账号没有对应社媒工具或目录暂不可用，请检查授权后重试";
const CHANGED: &str = "社媒工具参数或账号已变化，请重新查询";
const UNKNOWN: &str = "社媒查询未返回确定结果，请查看调用记录，不会自动重试";
const MAX_PAGE_BYTES: usize = 8 * 1024 * 1024;
const JS_SAFE_INTEGER: u64 = (1 << 53) - 1;

type PageResult<T> = Result<T, &'static str>;

fn schema_accepts(schema: &Value, args: &Map<String, Value>) -> bool {
    let required = schema["required"].as_array().into_iter().flatten();
    if !required
        .into_iter()
        .all(|key| key.as_str().is_some_and(|k| args.contains_key(k)))
    {
        return false;
    }
    args.iter().all(
        |(key, value)| match schema["properties"][key]["type"].as_str() {
            Some("integer" | "number") => value.is_u64(),
            Some("string") => value.is_string(),
            _ => false,
        },
    )
}

fn exact_member<'a>(
    catalog: &'a Value,
    account: &RemoteAccount,
    name: &str,
) -> PageResult<&'a str> {
    catalog["capabilities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["capability_id"].as_str())
        .find(|id| {
            account
                .route(id)
                .is_ok_and(|route| !route.group && route.id == name)
        })
        .ok_or(UNAVAILABLE)
}

fn parse_text(text: &str) -> Option<Value> {
    if text.len() > MAX_PAGE_BYTES {
        return None;
    }
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        return Some(value);
    }
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(text.get(start..=end)?).ok()
}

// 平台的 64 位帖子、评论标识不能交给 JS Number 舍入。
fn preserve_identifiers(data: &mut Value) {
    match data {
        Value::Number(id) if id.as_u64().is_some_and(|n| n > JS_SAFE_INTEGER) => {
            *data = Value::String(id.to_string());
        }
        Value::Array(items) => items.iter_mut().for_each(preserve_identifiers),
        Value::Object(fields) => fields.values_mut().for_each(preserve_identifiers),
        _ => {}
    }
}

fn page_data(result: rmcp::model::CallToolResult) -> PageResult<Value> {
    let mut data = result
        .structured_content
        .and_then(|value| match value {
            Value::String(text) => parse_text(&text),
            Value::Object(ref fields) if fields.is_empty() => None,
            Value::Object(_) | Value::Array(_) => Some(value),
            _ => None,
        })
        .or_else(|| {
            result
                .content
                .iter()
                .filter_map(|c| c.as_text())
                .find_map(|c| parse_text(&c.text))
        })
        .ok_or("社媒工具未返回可识别的数据")?;
    preserve_identifiers(&mut data);
    if serde_json::to_vec(&data).map_err(|_| UNKNOWN)?.len() > MAX_PAGE_BYTES {
        return Err("单页结果过大，请缩小查询范围");
    }
    Ok(data)
}

impl RemoteGateway {
    pub(in crate::acp::builtin_mcp) async fn social_page(
        &self,
        request: Value,
        scope: &str,
    ) -> Result<Value, (&'static str, bool)> {
        let cancel = CancellationToken::new();
        let _guard = cancel.clone().drop_guard();
        let context = RemoteContext {
            request_cancel: &cancel,
            authority_cancel: &cancel,
        };
        if request["action"] == "directory" {
            return self
                .social_sources(scope, context)
                .await
                .map_err(|msg| (msg, false));
        }
        let (id, name, args) = self
            .social_call(&request, scope, context)
            .await
            .map_err(|message| (message, false))?;
        tracing::info!(tool = name, "[workbench] 读取社媒数据页");
        let result = self
            .invoke((&id, args), context)
            .await
            .map_err(|_| (UNKNOWN, true))?;
        self.require_social_scope(scope)
            .await
            .map_err(|_| (UNKNOWN, true))?;
        if result.is_error == Some(true) {
            tracing::warn!(tool = name, "[workbench] 社媒工具返回失败");
            return Err(("网关未完成查询，请检查平台权限、额度或限流状态", true));
        }
        let data = page_data(result).map_err(|message| (message, true))?;
        Ok(json!({"structuredContent": {"data": data, "source": name}, "content": []}))
    }

    // 仅查看可发现的搜索成员，不执行任何平台查询；目录未命中时保持待核验。
    async fn social_sources(&self, scope: &str, context: RemoteContext<'_>) -> PageResult<Value> {
        let (account, _) = self.ready_for(context).await.map_err(|_| UNAVAILABLE)?;
        self.require_social_scope(scope).await?;
        let mut sources = Vec::new();
        for platform in ["douyin", "xiaohongshu", "wechat", "mp", "index"] {
            let query = match platform {
                "index" => json!({"platform":"douyin", "action":"index"}),
                _ => json!({"platform":platform, "action":"search"}),
            };
            let (name, _) = member(&query)?;
            let catalog = self
                .search(json!({"query":name}), context)
                .await
                .map_err(|_| UNAVAILABLE)?;
            if exact_member(&catalog, &account, name).is_ok() {
                sources.push(platform);
            }
        }
        self.ensure_current(&account).await.map_err(|_| CHANGED)?;
        self.require_social_scope(scope).await?;
        Ok(json!({"content":[],"structuredContent":{"sources":sources}}))
    }

    async fn social_call(
        &self,
        request: &Value,
        scope: &str,
        context: RemoteContext<'_>,
    ) -> PageResult<(String, &'static str, Map<String, Value>)> {
        let (name, key) = member(request)?;
        let args = arguments(request, key)?;
        let (account, _) = self.ready_for(context).await.map_err(|_| UNAVAILABLE)?;
        let catalog = self
            .search(json!({"query": name}), context)
            .await
            .map_err(|_| UNAVAILABLE)?;
        let member_id = exact_member(&catalog, &account, name)?;
        let detail = self
            .read(member_id, context)
            .await
            .map_err(|_| UNAVAILABLE)?;
        let detail = detail.structured_content.ok_or(CHANGED)?;
        let item = &detail["capability"];
        let id = item["capability_id"].as_str().ok_or(CHANGED)?;
        if !schema_accepts(&item["input_schema"], &args)
            || !account.route(id).is_ok_and(|r| r.id == name && !r.group)
        {
            return Err(CHANGED);
        }
        self.require_social_scope(scope).await?;
        self.ensure_current(&account).await.map_err(|_| CHANGED)?;
        Ok((id.to_owned(), name, args))
    }

    async fn require_social_scope(&self, expected: &str) -> PageResult<()> {
        let scope = crate::commands::mcp_cli_config::account_scope(&self.db)
            .await
            .map_err(|_| CHANGED)?;
        if scope != expected {
            return Err(CHANGED);
        }
        Ok(())
    }
}
