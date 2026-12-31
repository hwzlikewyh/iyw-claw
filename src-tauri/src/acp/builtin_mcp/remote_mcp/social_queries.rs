use super::{PageResult, CHANGED};
use serde_json::{json, Map, Value};

const MAX_ARGUMENT_BYTES: usize = 4096;
const MAX_URL_BYTES: usize = 2048;
const MAX_KEYWORD_CHARS: usize = 100;
const SMALL_BATCH: u64 = 10;
const MAX_OFFSET: u64 = 100_000;
const INVALID: &str = "请核对平台、关键词、账号标识或 HTTPS 分享链接";
type Member = (&'static str, &'static str);

// 页面的字段只能选取这些只读成员，不能指定网关工具、访问凭据或任意附加参数。
pub(super) fn member(request: &Value) -> PageResult<Member> {
    let action = request["action"].as_str().ok_or(INVALID)?;
    let link = request["target"]
        .as_str()
        .is_some_and(|v| v.starts_with("https://"));
    match request["platform"].as_str() {
        Some("douyin") if action == "resolve" && douyin_handle(request).is_some() => {
            Ok(("douyin_web_handler_user_profile_v2", "unique_id"))
        }
        Some("douyin") => douyin(action, link),
        Some("xiaohongshu") => notes(action, link),
        Some("wechat") => channels(action, link),
        Some("mp") => articles(action),
        _ => Err(INVALID),
    }
}

// 抖音号与主页中的 sec_uid 不同。精确查号后仍由插件核对返回账号。
fn douyin_handle(request: &Value) -> Option<&str> {
    let target = request["target"].as_str()?.trim();
    let handle = target.strip_prefix('@').unwrap_or(target);
    (valid_id(handle) && !handle.contains('@')).then_some(handle)
}

fn douyin(action: &str, link: bool) -> PageResult<Member> {
    match action {
        "search" => Ok(("douyin_search_fetch_video_search_v2", "keyword")),
        "index" => Ok(("douyin_index_fetch_item_query", "query")),
        "resolve" => Ok(("douyin_search_fetch_user_search_v2", "keyword")),
        "account" => Ok(("douyin_web_fetch_user_post_videos", "sec_user_id")),
        "post" if link => Ok(("douyin_web_fetch_one_video_by_share_url", "share_url")),
        "post" => Ok(("douyin_web_fetch_one_video_v2", "aweme_id")),
        "comments" => Ok(("douyin_web_fetch_video_comments", "aweme_id")),
        "replies" => Ok(("douyin_web_fetch_video_comment_replies", "item_id")),
        _ => Err(INVALID),
    }
}

fn notes(action: &str, link: bool) -> PageResult<Member> {
    match action {
        "search" => Ok(("xiaohongshu_app_v2_search_notes", "keyword")),
        "resolve" => Ok(("xiaohongshu_app_v2_search_users", "keyword")),
        "account" => Ok(("xiaohongshu_app_v2_get_user_posted_notes", "user_id")),
        "post" if link => Ok(("xiaohongshu_app_v2_get_image_note_detail", "share_text")),
        "post" => Ok(("xiaohongshu_app_v2_get_image_note_detail", "note_id")),
        "comments" => Ok(("xiaohongshu_app_v2_get_note_comments", "note_id")),
        "replies" => Ok(("xiaohongshu_app_v2_get_note_sub_comments", "note_id")),
        _ => Err(INVALID),
    }
}

fn channels(action: &str, link: bool) -> PageResult<Member> {
    match action {
        "search" => Ok(("wechat_search_v2_fetch_search_videos", "keyword")),
        "resolve" => Err("视频号请使用以 @finder 结尾的账号标识，暂不支持昵称查找"),
        "account" => Ok(("wechat_channels_v2_fetch_user_videos", "username")),
        "post" if link => Ok(("wechat_channels_v2_fetch_video_detail", "share_url")),
        "post" => Ok(("wechat_channels_v2_fetch_video_detail", "object_id")),
        "comments" | "replies" => Ok(("wechat_channels_v2_fetch_video_comments", "object_id")),
        _ => Err(INVALID),
    }
}

fn articles(action: &str) -> PageResult<Member> {
    match action {
        "search" | "resolve" => Ok(("wechat_search_v2_fetch_search", "keyword")),
        "account" => Ok(("wechat_mp_v2_fetch_account_articles", "username")),
        "post" => Ok(("wechat_mp_v2_fetch_article_detail", "url")),
        "comments" => Ok(("wechat_mp_v2_fetch_article_comments", "url")),
        "replies" => Ok(("wechat_mp_v2_fetch_comment_replies", "url")),
        _ => Err(INVALID),
    }
}

fn valid_link(platform: &Value, value: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(value) else {
        return false;
    };
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || value.len() > MAX_URL_BYTES
        || url.path() == "/"
    {
        return false;
    }
    let host = url.host_str().unwrap_or_default();
    match platform.as_str() {
        Some("douyin") => matches!(
            host,
            "douyin.com" | "www.douyin.com" | "v.douyin.com" | "www.iesdouyin.com"
        ),
        Some("xiaohongshu") => matches!(
            host,
            "www.xiaohongshu.com" | "xiaohongshu.com" | "xhslink.com" | "www.xhslink.com"
        ),
        Some("wechat") => matches!(
            host,
            "channels.weixin.qq.com" | "weixin.qq.com" | "channel.weixin.qq.com"
        ),
        Some("mp") => {
            host == "mp.weixin.qq.com" && (url.path() == "/s" || url.path().starts_with("/s/"))
        }
        _ => false,
    }
}

fn valid_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_KEYWORD_CHARS
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-@.".contains(&b))
}

fn target_value<'a>(request: &'a Value, target: &str) -> PageResult<&'a str> {
    if target == "unique_id" {
        return douyin_handle(request).ok_or(INVALID);
    }
    let value = request["target"].as_str().map(str::trim).ok_or(INVALID)?;
    if value.is_empty() || value.contains(char::is_control) {
        return Err(INVALID);
    }
    let valid = match target {
        "keyword" | "query" => value.chars().count() <= MAX_KEYWORD_CHARS,
        "username" if request["platform"] == "wechat" => value
            .strip_suffix("@finder")
            .is_some_and(|id| valid_id(value) && !id.is_empty() && !id.contains('@')),
        "url" | "share_text" | "share_url" => valid_link(&request["platform"], value),
        _ => valid_id(value),
    };
    valid.then_some(value).ok_or(INVALID)
}

fn paging_keys(request: &Value) -> &'static [&'static str] {
    match (request["platform"].as_str(), request["action"].as_str()) {
        (Some("douyin"), Some("search")) => &["cursor", "search_id", "backtrace"],
        (Some("douyin"), Some("account")) => &["max_cursor"],
        (Some("douyin"), Some("comments" | "replies")) => &["cursor"],
        (Some("xiaohongshu"), Some("search")) => &["page", "search_id", "search_session_id"],
        (Some("xiaohongshu"), Some("account")) => &["cursor"],
        (Some("xiaohongshu"), Some("comments" | "replies")) => &["cursor", "index"],
        (Some("wechat" | "mp"), Some("search")) => &["cursor"],
        (Some("wechat"), Some("account" | "comments" | "replies")) => &["last_buffer"],
        (Some("mp"), Some("account" | "replies")) => &["offset"],
        (Some("mp"), Some("comments")) => &["buffer"],
        _ => &[],
    }
}

fn page_arg(request: &Value, key: &str, value: &Value) -> bool {
    let token = || {
        value
            .as_str()
            .is_some_and(|s| s.len() <= MAX_ARGUMENT_BYTES && !s.contains(char::is_control))
    };
    match key {
        "offset" if request["platform"] == "mp" && request["action"] == "account" => token(),
        "page" | "index" | "offset" => value.as_u64().is_some_and(|n| n <= MAX_OFFSET),
        "cursor" if request["platform"] == "douyin" => value.is_u64(),
        "cursor" | "max_cursor" | "last_buffer" | "buffer" | "search_id" | "backtrace"
        | "search_session_id" => token(),
        _ => false,
    }
}

// 兼容旧插件的分页请求。新版工具只接收对应平台的游标字段。
fn previous_page(
    request: &Value,
    page: &Map<String, Value>,
    mut args: Map<String, Value>,
) -> PageResult<Map<String, Value>> {
    let offset = page
        .get("offset")
        .filter(|value| page_arg(request, "offset", value))
        .ok_or(CHANGED)?;
    let keys: &[&str] = match request["platform"].as_str() {
        Some("douyin")
            if page.len() == 4
                && page
                    .get("page")
                    .is_some_and(|number| page_arg(request, "page", number)) =>
        {
            args.insert("cursor".into(), offset.clone());
            &["search_id", "backtrace"]
        }
        Some("wechat" | "mp") if page.len() == 2 => &["cursor"],
        _ => return Err(CHANGED),
    };
    for &key in keys {
        let value = page
            .get(key)
            .filter(|value| page_arg(request, key, value))
            .ok_or(CHANGED)?;
        args.insert(key.into(), value.clone());
    }
    Ok(args)
}

pub(super) fn arguments(request: &Value, target: &str) -> PageResult<Map<String, Value>> {
    let mut args = Map::from_iter([(target.to_owned(), json!(target_value(request, target)?))]);
    if target == "sec_user_id" && request["limit"].as_u64().is_some_and(|n| n <= SMALL_BATCH) {
        args.insert("count".into(), json!(SMALL_BATCH));
    }
    if matches!(request["platform"].as_str(), Some("wechat" | "mp")) {
        args.insert("raw".into(), json!(false));
        if request["platform"] == "mp" && request["action"] == "resolve" {
            args.insert("business_type".into(), json!("account"));
        } else if request["platform"] == "mp" && request["action"] == "search" {
            args.insert("business_type".into(), json!("article"));
        }
    }
    if request["action"] == "replies" {
        let parent = request["parent"]
            .as_str()
            .filter(|s| valid_id(s))
            .ok_or(INVALID)?;
        let key = if request["platform"] == "mp" {
            "content_id"
        } else {
            "comment_id"
        };
        args.insert(key.into(), json!(parent));
    }
    if request["next"].is_null() {
        return Ok(args);
    }
    let keys = paging_keys(request);
    let page = request["next"].as_object().ok_or(CHANGED)?;
    if request["action"] == "search" && page.contains_key("offset") {
        return previous_page(request, page, args);
    }
    if keys.is_empty() || keys.len() != page.len() {
        return Err(CHANGED);
    }
    for (key, value) in page {
        if !keys.contains(&key.as_str()) || !page_arg(request, key, value) {
            return Err(CHANGED);
        }
        args.insert(key.clone(), value.clone());
    }
    Ok(args)
}
