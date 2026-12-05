use crate::{account_data::Profile, service::Service};
use gpui_kit::{assets::IconName, component::Icon, *};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Presentation {
    scope: (Option<String>, Option<String>),
    version: u64,
    refreshed: Option<Instant>,
    labels: HashMap<String, String>,
    images: HashMap<String, Arc<Image>>,
}
impl Global for Presentation {}

pub(crate) fn refresh(profile: &Profile, api: Option<Service>, cx: &mut App) {
    let scope = (profile.user_id.clone(), profile.org_code.clone());
    let previous = cx.try_global::<Presentation>();
    let same = previous.is_some_and(|p| p.scope == scope);
    if profile.logged_in
        && same
        && previous
            .and_then(|p| p.refreshed)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
    {
        return;
    }
    let version = previous.map_or(1, |p| p.version + 1);
    if !same || !profile.logged_in {
        cx.set_global(Presentation { version, ..Default::default() });
        cx.refresh_windows();
    }
    if !profile.logged_in {
        return;
    }
    let Some(api) = api else {
        return;
    };
    let state = cx.global_mut::<Presentation>();
    state.version = version;
    state.scope = scope;
    state.refreshed = Some(Instant::now());
    cx.spawn(async move |cx| {
        let source = api.clone();
        let result = cx
            .background_executor()
            .spawn(async move { catalog(&source) })
            .await;
        let Ok((urls, labels)) = result else {
            return;
        };
        let current = cx.update(|cx| {
            let state = cx.global_mut::<Presentation>();
            if state.version != version { return false; }
            state.labels = labels.iter().map(|((_, slug), name)| (slug.clone(), name.clone())).collect();
            cx.refresh_windows();
            true
        });
        if !current { return; }
        for ((_, slug), _) in labels {
            let Some(url) = urls.get(&slug) else {
                continue;
            };
            let api = api.clone();
            let url = url.clone();
            let image = cx
                .background_executor()
                .spawn(async move { api.account_image(&url) })
                .await;
            if let Ok(image) = image {
                let current = cx.update(|cx| {
                    let state = cx.global_mut::<Presentation>();
                    if state.version != version {
                        return false;
                    }
                    state.images.insert(slug, image);
                    cx.refresh_windows();
                    true
                });
                if !current {
                    return;
                }
            }
        }
    })
    .detach();
}

pub(crate) fn label<'a>(slug: Option<&str>, fallback: &'a str, cx: &'a App) -> &'a str {
    slug.and_then(|s| cx.try_global::<Presentation>()?.labels.get(s)).map_or(fallback, String::as_str)
}

pub(crate) fn icon(slug: Option<&str>, fallback: IconName, size: Pixels, cx: &App) -> AnyElement {
    let image = slug.and_then(|slug| cx.try_global::<Presentation>()?.images.get(slug));
    match image {
        Some(image) => img(image.clone())
            .size(size)
            .rounded(px(2.))
            .object_fit(ObjectFit::Contain)
            .flex_shrink_0()
            .into_any_element(),
        None => Icon::from(fallback)
            .size(size)
            .flex_shrink_0()
            .into_any_element(),
    }
}

pub(crate) type CatalogLabels = HashMap<(String, String), String>;

pub(crate) fn catalog(api: &Service) -> Result<(HashMap<String, String>, CatalogLabels), String> {
    let mut urls = HashMap::new();
    let mut labels = HashMap::new();
    let mut page = 1;
    loop {
        let data: Value = api.call(
            "skill_market_list",
            json!({"params":{"view":"market","publisherType":"all","pageSize":100,"page":page}}),
        )?;
        let rows = data["items"].as_array().ok_or("无法读取市场图标目录")?;
        for row in rows
            .iter()
            .filter(|row| row["installedVersion"].is_string())
        {
            if row["currentVersion"]["packageType"] == "plugin" {
                if let (Some(id), Some(slug), Some(label)) = (
                    row["id"].as_str(),
                    row["slug"].as_str(),
                    row["displayName"].as_str().filter(|s| !s.trim().is_empty()),
                ) {
                    labels.insert((id.to_owned(), slug.to_owned()), label.to_owned());
                }
            }
            if let (Some(key), Some(url)) = (
                row["slug"].as_str(),
                row["iconUrl"]
                    .as_str()
                    .filter(|s| s.starts_with("https://")),
            ) {
                urls.insert(key.to_owned(), url.to_owned());
            }
        }
        if rows.is_empty()
            || page * data["pageSize"].as_u64().unwrap_or(100).max(1)
                >= data["total"].as_u64().unwrap_or(0)
        {
            break;
        }
        page += 1;
    }
    Ok((urls, labels))
}
