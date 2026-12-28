use crate::workspace::Workspace;
use serde_json::Value;

impl Workspace {
    pub(super) fn load_scenario_images(&mut self, cx: &mut gpui_kit::Context<Self>) {
        let Some(Ok(catalog)) = &self.home.scenarios else {
            return;
        };
        let urls: Vec<_> = catalog["scenarios"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|item| item["categoryKey"] == self.home.category)
            .filter_map(|item| item["icon"].as_str())
            .filter(|url| url.starts_with("https://"))
            .filter(|url| !self.home.scenario_images.contains_key(*url))
            .map(str::to_owned)
            .collect();
        let epoch = self.controls.epoch;
        for url in urls {
            self.home.scenario_images.insert(url.clone(), None);
            let image_url = url.clone();
            self.run(
                cx,
                move |api| api.catalog_icon(&image_url),
                move |s, result, _| {
                    if s.controls.epoch != epoch || !s.home.scenario_images.contains_key(&url) {
                        return;
                    }
                    match result {
                        Ok(image) => { s.home.scenario_images.insert(url, Some(image)); }
                        Err(_) => { s.home.scenario_images.remove(&url); }
                    }
                },
            );
        }
    }
    pub(super) fn scenario_image(&self, item: &Value) -> Option<std::sync::Arc<gpui_kit::Image>> {
        self.home
            .scenario_images
            .get(item["icon"].as_str()?)
            .and_then(Clone::clone)
    }
}
