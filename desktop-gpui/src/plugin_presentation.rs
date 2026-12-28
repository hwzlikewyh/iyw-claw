use crate::{account_data::Profile, service::Service};
use gpui_kit::{assets::IconName, component::Icon, *};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(PartialEq)]
struct IconSource {
    url: String,
    updated_at: String,
    installed_version: String,
}

#[derive(Default)]
struct Presentation {
    scope: (Option<String>, Option<String>),
    version: u64,
    refreshed: Option<Instant>,
    labels: HashMap<String, String>,
    images: HashMap<String, (IconSource, Arc<Image>)>,
}
impl Global for Presentation {}

pub(crate) fn refresh(profile: &Profile, api: Option<Service>, cx: &mut App) {
    let scope = (profile.user_id.clone(), profile.org_code.clone());
    let previous = cx.try_global::<Presentation>();
    let same = previous.is_some_and(|p| p.scope == scope);
    let active = profile.logged_in && !profile.workspace_pending;
    if active
        && same
        && previous
            .and_then(|p| p.refreshed)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
    {
        return;
    }
    let version = previous.map_or(1, |p| p.version + 1);
    if !same || !active {
        cx.set_global(Presentation { version, ..Default::default() });
        cx.refresh_windows();
    }
    if !active {
        return;
    }
    let Some(api) = api else {
        return;
    };
    let state = cx.global_mut::<Presentation>();
    state.version = version;
    state.scope = scope;
    state.refreshed = Some(Instant::now());
    cx.spawn(async move |cx| load_icons(api, version, cx).await).detach();
}

async fn load_icons(api: Service, version: u64, cx: &mut AsyncApp) {
    let source = api.clone();
    let result = cx.background_executor().spawn(async move { read_catalog(&source) }).await;
    let Ok((mut icons, labels)) = result else { return };
    let labels = labels.into_iter().map(|((_, slug), name)| (slug, name)).collect();
    let current = cx.update(|cx| {
        let state = cx.global_mut::<Presentation>();
        if state.version != version { return false; }
        if state.update_catalog(labels, &mut icons) {
            cx.refresh_windows();
        }
        true
    });
    if !current { return; }
    for (slug, source) in icons {
        let api = api.clone();
        let (source, result) = cx.background_executor().spawn(async move {
            let image = api.catalog_icon(&source.url);
            (source, image)
        }).await;
        let current = cx.update(|cx| {
            let state = cx.global_mut::<Presentation>();
            if state.version != version { return false; }
            if let Ok(image) = result {
                state.images.insert(slug, (source, image));
                cx.refresh_windows();
            }
            true
        });
        if !current { return; }
    }
}

impl Presentation {
    // 同一工作空间刷新资料时，只补读新增、变更或上次未成功的插件图标。
    fn update_catalog(
        &mut self,
        labels: HashMap<String, String>,
        icons: &mut HashMap<String, IconSource>,
    ) -> bool {
        let before = self.images.len();
        self.images.retain(|slug, (source, _)| {
            labels.contains_key(slug) && icons.get(slug) == Some(source)
        });
        icons.retain(|slug, _| labels.contains_key(slug) && !self.images.contains_key(slug));
        if self.labels == labels {
            return before != self.images.len();
        }
        self.labels = labels;
        true
    }
}

pub(crate) fn label<'a>(slug: Option<&str>, fallback: &'a str, cx: &'a App) -> &'a str {
    slug.and_then(|s| cx.try_global::<Presentation>()?.labels.get(s)).map_or(fallback, String::as_str)
}

pub(crate) fn icon(slug: Option<&str>, fallback: IconName, size: Pixels, cx: &App) -> AnyElement {
    let image = slug.and_then(|slug| cx.try_global::<Presentation>()?.images.get(slug));
    match image {
        Some((_, image)) => img(image.clone())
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
    let (icons, labels) = read_catalog(api)?;
    let urls = icons.into_iter().map(|(slug, source)| (slug, source.url)).collect();
    Ok((urls, labels))
}

fn read_catalog(api: &Service) -> Result<(HashMap<String, IconSource>, CatalogLabels), String> {
    let mut icons = HashMap::new();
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
                icons.insert(key.to_owned(), IconSource {
                    url: url.to_owned(),
                    updated_at: row["updatedAt"].as_str().unwrap_or_default().to_owned(),
                    installed_version: row["installedVersion"].as_str().unwrap_or_default().to_owned(),
                });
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
    Ok((icons, labels))
}
