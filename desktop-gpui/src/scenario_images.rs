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
        for url in urls {
            self.home.scenario_images.insert(url.clone(), None);
            let image_url = url.clone();
            self.run(
                cx,
                move |api| api.account_image(&image_url),
                move |s, result, _| {
                    if let Ok(image) = result {
                        s.home.scenario_images.insert(url, Some(image));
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
