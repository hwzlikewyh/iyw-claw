use super::*;

impl Workspace {
    pub(super) fn usage_details(&self, agent: &str, cx: &App) -> Div {
        let c = Colors::get(cx);
        let stats = &self.session_usage.stats;
        let mut details = v_flex()
            .gap_1()
            .border_t_1()
            .border_color(c.border)
            .pt_2()
            .child(div().font_weight(FontWeight::MEDIUM).child("累计用量"));
        for (key, label) in [
            ("input_tokens", "输入"),
            ("output_tokens", "输出"),
            ("cache_read_input_tokens", "缓存读取"),
            ("cache_creation_input_tokens", "缓存写入"),
        ] {
            if agent != "grok" {
                details = details.child(row(label, number(stats["total_usage"][key].as_u64()), c));
            }
        }
        let sum = [
            "input_tokens",
            "output_tokens",
            "cache_read_input_tokens",
            "cache_creation_input_tokens",
        ]
        .into_iter()
        .try_fold(0u64, |sum, key| {
            sum.checked_add(stats["total_usage"][key].as_u64()?)
        });
        details = details.child(row(
            "总计",
            number(stats["total_tokens"].as_u64().or(sum)),
            c,
        ));
        self.usage_model_details(details, cx)
    }
    fn usage_model_details(&self, mut details: Div, cx: &App) -> Div {
        let c = Colors::get(cx);
        let scope = self.selector_scope();
        let choice = self.selector_selection();
        if let Some(model) = self.controls.catalogs.get(&scope.0).and_then(|catalog| {
            catalog
                .models
                .iter()
                .find(|m| Some(&m.id) == choice.values.get("model"))
        }) {
            details = details.child(row("模型", model.name.clone(), c));
            for (key, label) in [
                ("context_window", "模型上下文"),
                ("max_input_tokens", "最大输入"),
                ("max_output_tokens", "最大输出"),
            ] {
                if let Some(value) = model.limits[key].as_u64().filter(|n| *n > 0) {
                    details = details.child(row(label, number(Some(value)), c));
                }
            }
        }
        details
    }
}
