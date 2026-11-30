use super::*;
use std::{collections::HashMap, sync::Arc};

#[derive(Default)]
pub(super) struct MenuIcons {
    by_key: HashMap<String, String>,
    plugin_labels: HashMap<(String, String), String>,
    images: HashMap<String, Option<Arc<Image>>>,
    loading: bool,
}

impl Menu {
    pub(super) fn load_icons(&mut self, cx: &mut Context<Self>) {
        if self.icons.loading || !self.icons.by_key.is_empty() {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.icons.loading = true;
        cx.spawn(async move |owner, cx| {
            let result = cx.background_executor().spawn(async move { catalog(&api) }).await;
            let _ = owner.update(cx, |s, cx| {
                s.icons.loading = false;
                if let Ok((by_key, labels)) = result {
                    s.icons.by_key = by_key;
                    s.icons.plugin_labels = labels;
                    s.load_row_images(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn load_row_images(&mut self, cx: &mut Context<Self>) {
        for row in self.plugins.rows.iter_mut().flatten() {
            if let Action::Source(Choice::Plugin(plugin)) = &mut row.action {
                let key = (plugin.plugin_id.clone(), plugin.plugin_slug.clone());
                if let Some(label) = self.icons.plugin_labels.get(&key) {
                    row.label.clone_from(label);
                    plugin.label.clone_from(label);
                }
            }
        }
        let Some(api) = self.api.clone() else { return };
        let urls: std::collections::HashSet<_> = self
            .skills
            .rows
            .iter()
            .chain(self.plugins.rows.iter())
            .flatten()
            .filter_map(|row| self.icons.by_key.get(&row.key))
            .filter(|url| !self.icons.images.contains_key(*url))
            .cloned()
            .collect();
        for url in urls {
            self.icons.images.insert(url.clone(), None);
            let api = api.clone();
            cx.spawn(async move |view, cx| {
                let key = url.clone();
                let result = cx.background_executor().spawn(async move { api.account_image(&url) }).await;
                let _ = view.update(cx, |s, cx| {
                    if let Ok(image) = result {
                        s.icons.images.insert(key, Some(image));
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    pub(super) fn item_icon(&self, item: &Item, cx: &App) -> Option<AnyElement> {
        let icon = item.icon?;
        let image = self
            .icons
            .by_key
            .get(&item.key)
            .and_then(|url| self.icons.images.get(url))
            .and_then(Clone::clone);
        Some(match image {
            Some(image) => img(image)
                .size(rems(1.))
                .flex_shrink_0()
                .object_fit(ObjectFit::Contain)
                .rounded(px(2.))
                .into_any_element(),
            None => Icon::from(icon)
                .size(rems(1.))
                .text_color(cx.theme().muted_foreground)
                .flex_shrink_0()
                .into_any_element(),
        })
    }
}

type CatalogLabels = HashMap<(String, String), String>;

fn catalog(api: &Service) -> Result<(HashMap<String, String>, CatalogLabels), String> {
    let mut urls = HashMap::new();
    let mut labels = HashMap::new();
    let mut page = 1;
    loop {
        let data: Value = api.call(
            "skill_market_list",
            json!({"params":{"view":"market","publisherType":"all","pageSize":100,"page":page}}),
        )?;
        let rows = data["items"].as_array().ok_or("无法读取市场图标目录")?;
        for row in rows.iter().filter(|row| row["installedVersion"].is_string()) {
            if row["packageType"] == "plugin" && row["slug"] != "iyw-openfilm" {
                if let (Some(id), Some(slug), Some(label)) = (row["id"].as_str(), row["slug"].as_str(), row["displayName"].as_str().filter(|s| !s.trim().is_empty())) {
                    labels.insert((id.to_owned(), slug.to_owned()), label.to_owned());
                }
            }
            if let (Some(key), Some(url)) =
                (row["slug"].as_str(), row["iconUrl"].as_str().filter(|s| s.starts_with("https://")))
            {
                urls.insert(key.to_owned(), url.to_owned());
            }
        }
        if rows.is_empty()
            || page * data["pageSize"].as_u64().unwrap_or(100).max(1) >= data["total"].as_u64().unwrap_or(0)
        {
            break;
        }
        page += 1;
    }
    Ok((urls, labels))
}
