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
            let result = cx.background_executor().spawn(async move { crate::plugin_presentation::catalog(&api) }).await;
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
