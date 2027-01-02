use super::social_job::{Job, STOPPED};
use super::social_policy::{Budget, INVALID};
use super::AutomationEngine;
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use tokio::sync::Semaphore;

pub(super) const MAX_PARALLEL: u32 = 8;
static PAGE_SLOTS: Semaphore = Semaphore::const_new(MAX_PARALLEL as usize);

pub(super) fn parallelism(recipe: &Value) -> Result<u32, &'static str> {
    match recipe.get("concurrency") {
        None => Ok(1),
        Some(value) => value
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (1..=MAX_PARALLEL).contains(n))
            .ok_or(INVALID),
    }
}

// 只有相互独立的评论串可同时请求。先预扣整批额度，任何一项越界都不外发。
fn reserve(budget: &mut Budget, recipe: &Value, inputs: &[Value]) -> Result<u32, String> {
    let width = u32::try_from(inputs.len()).map_err(|_| INVALID)?;
    if width == 0 || width > parallelism(recipe)? {
        return Err(INVALID.into());
    }
    let mut threads = BTreeSet::new();
    for input in inputs {
        let action = input["action"].as_str().ok_or(INVALID)?;
        let target = input["target"].as_str().ok_or(INVALID)?;
        let parent = match action {
            "comments" => "",
            "replies" => input["parent"].as_str().ok_or(INVALID)?,
            _ if width == 1 => "",
            _ => return Err(INVALID.into()),
        };
        if !threads.insert((target, parent)) {
            return Err(INVALID.into());
        }
        budget.allow_read(recipe, input)?;
    }
    Ok(width)
}

impl Job {
    pub(super) async fn read_batch(
        &self,
        (engine, budget): (&AutomationEngine, &mut Budget),
        (recipe, mut step): (&Value, Value),
    ) -> Result<Value, String> {
        let Value::Array(inputs) = step["input"].take() else {
            return Err(INVALID.into());
        };
        let width = reserve(budget, recipe, &inputs)?;
        let _slots = PAGE_SLOTS.acquire_many(width).await.map_err(|_| STOPPED)?;
        // 排队期间可能暂停、撤销或切换组织，拿到名额后再次检查授权与本地任务。
        let scope = self.active_scope(engine, recipe).await?;
        let scope = scope.as_str();
        let mut pages = stream::iter(inputs)
            .map(move |input| async move { engine.collect_one_page(input, scope).await })
            .buffered(width as usize)
            .map(outcome);
        // 按派发顺序逐页写入，已收到的前序页不必等待最慢的一页。
        let mut failed = 0;
        for position in 0..width {
            if position > 0 && step["kind"] != "pending" {
                return Err(INVALID.into());
            }
            let page = pages.next().await.ok_or(INVALID)?;
            failed += u32::from(page.get("issue").is_some());
            step = self
                .commit_page(engine, (recipe, step["cursor"].take(), page))
                .await?;
        }
        if failed != 0 {
            tracing::warn!(
                width,
                failed,
                "[automation] 社媒查询有未完成页，已保存本批可用结果"
            );
        }
        Ok(step)
    }
}

// 仅允许确定的单页问题继续下一个独立对象。限流、额度、授权、执行未知等默认停止派发。
fn outcome(page: Result<Value, String>) -> Value {
    match page {
        Ok(data) => data,
        Err(reason) => {
            let isolated = crate::acp::builtin_mcp::social_error::isolated(&reason);
            json!({"issue": reason, "halt": !isolated})
        }
    }
}
