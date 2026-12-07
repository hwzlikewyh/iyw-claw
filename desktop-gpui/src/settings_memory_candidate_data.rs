use super::*;
pub(super) fn read_candidates(api: &Service) -> Result<Value, String> {
    for attempt in 0..2 {
        let (mut values, mut revision) = (Vec::new(), None);
        loop {
            let page: Value = api.call(
                "list_user_memory_candidates",
                json!({"request":{"status":null,"offset":values.len(),"limit":100}}),
            )?;
            if revision
                .as_ref()
                .is_some_and(|revision| *revision != page["revision"])
            {
                if attempt == 0 {
                    break;
                }
                return Err("记忆候选在读取期间发生变化，请重试。".into());
            }
            revision = Some(page["revision"].clone());
            let total = page["total"].as_u64().unwrap_or(0) as usize;
            let next = page["candidates"].as_array().cloned().unwrap_or_default();
            let empty = next.is_empty();
            values.extend(next);
            if empty || values.len() >= total {
                return Ok(json!({"candidates":values,"revision":revision,"total":total}));
            }
        }
    }
    Err("读取记忆候选失败".into())
}
