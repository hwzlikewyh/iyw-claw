use serde_json::{json, Map, Value};

// 1.1.1 读取 aweme_list 和 offset。只转接 V2 明确给出的内容卡片与游标，不猜测翻页步长。
pub(super) fn adapt_page(request: &Value, data: &mut Value) {
    let Some(platform) = request["platform"].as_str() else {
        return;
    };
    let Some(action) = request["action"].as_str() else {
        return;
    };
    if !data["data"].is_object() {
        return;
    }
    match (platform, action) {
        ("douyin", "search") => adapt_search(data),
        ("douyin", "resolve") => add_handle_match(request, data),
        ("mp", "account" | "search") => articles(&mut data["data"]),
        ("mp", "post") => article_detail(&mut data["data"]),
        ("mp", "comments") => article_comments(&mut data["data"]),
        ("mp", "replies") => {
            if let Some(parent) = request["parent"].as_str() {
                adapt_replies(&mut data["data"], parent);
            }
        }
        _ => (),
    }
}

fn article_url(raw: &str) -> Option<String> {
    let mut url = reqwest::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "https" | "http")
        || url.host_str() != Some("mp.weixin.qq.com")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !(url.path() == "/s" || url.path().starts_with("/s/"))
    {
        return None;
    }
    url.set_scheme("https").ok()?;
    url.set_fragment(None);
    let query: Vec<_> = url
        .query_pairs()
        .filter(|(k, _)| matches!(k.as_ref(), "__biz" | "mid" | "idx" | "sn"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    url.set_query(None);
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    Some(url.into())
}

// 只规范化平台返回的公众号原文链接。用户输入仍须先通过 HTTPS 与域名校验。
fn articles(data: &mut Value) {
    let Some(rows) = data.get_mut("articles").and_then(Value::as_array_mut) else {
        return;
    };
    for row in rows {
        if let Some(link) = row.get_mut("url") {
            *link = link
                .as_str()
                .and_then(article_url)
                .map(Value::String)
                .unwrap_or_default();
        }
    }
}

fn article_detail(data: &mut Value) {
    let Some(title) = data["content"]["title"].as_str().filter(|s| !s.is_empty()) else {
        return;
    };
    if data["title"].is_null() {
        data["title"] = Value::String(title.to_owned());
    }
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(id) if !id.is_empty() => Some(id.to_owned()),
        Value::Number(id) if id.is_u64() => Some(id.to_string()),
        _ => None,
    }
}

// 公众号的回复编号仅在同一主评论下唯一，沿用旧版能识别的字段并避免重名。
fn adapt_replies(row: &mut Value, parent: &str) {
    let Some(obj) = row.as_object_mut() else {
        return;
    };
    if obj.contains_key("reply_list") || !obj.get("replies").is_some_and(Value::is_array) {
        return;
    }
    let Some(Value::Array(mut replies)) = obj.remove("replies") else {
        return;
    };
    for reply in &mut replies {
        if let Some(id) = scalar(&reply["reply_id"]) {
            reply["cid"] = json!(format!("mp_{parent}_{id}"));
        }
    }
    obj.insert("reply_list".into(), Value::Array(replies));
}

fn article_comments(data: &mut Value) {
    let Some(rows) = data.get_mut("comments").and_then(Value::as_array_mut) else {
        return;
    };
    for row in rows {
        if let Some(parent) = scalar(&row["content_id"]) {
            adapt_replies(row, &parent);
        }
    }
}

fn adapt_search(data: &mut Value) {
    let Some(page) = data.get_mut("data").and_then(Value::as_object_mut) else {
        return;
    };
    if page.contains_key("aweme_list") || !page.get("business_data").is_some_and(Value::is_array) {
        return;
    }
    let Some(Value::Array(cards)) = page.remove("business_data") else {
        return;
    };
    let count = cards.len();
    let videos: Vec<_> = cards
        .into_iter()
        .filter_map(|mut card| {
            card.get_mut("data")?
                .get_mut("aweme_info")
                .filter(|v| v.is_object())
                .map(Value::take)
        })
        .collect();
    if count != 0 && videos.is_empty() {
        page.insert("success".into(), Value::Bool(false));
        return;
    }
    page.insert("aweme_list".into(), Value::Array(videos));
    copy_cursor(page);
}

fn copy_cursor(page: &mut Map<String, Value>) {
    let Some(config) = page.get("business_config") else {
        return;
    };
    let next = &config["next_page"];
    if !next["cursor"].as_u64().is_some_and(|n| n > 0) {
        page.insert("has_more".into(), Value::Bool(false));
        return;
    }
    let fields = [
        ("next_offset", next["cursor"].clone()),
        ("search_id", next["search_id"].clone()),
        ("backtrace", config["backtrace"].clone()),
        ("has_more", config["has_more"].clone()),
    ];
    for (key, value) in fields {
        if !value.is_null() {
            page.insert(key.to_owned(), value);
        }
    }
}

// 旧插件按 name 精确匹配账号。保留真实昵称，仅在账号相符时补充独立的精确匹配结果。
fn add_handle_match(request: &Value, data: &mut Value) {
    let user = &data["data"]["user_info"];
    let Some(handle) = user["unique_id"].as_str() else {
        return;
    };
    let Some(id) = user["sec_uid"].as_str() else {
        return;
    };
    if request["target"] == handle && !handle.is_empty() {
        let matched = json!({"name":handle,"sec_uid":id});
        data["data"]["matched_handle"] = matched;
    }
}
