use super::*;

impl Render for ModelPicker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let models = self.models(cx);
        self.active = self.active.min(models.len().saturating_sub(1));
        let message = self
            .owner
            .upgrade()
            .and_then(|o| {
                o.read(cx).controls.catalogs.get(&self.scope.0).map(|c| {
                    if c.loading {
                        "加载模型中…".into()
                    } else {
                        c.error.clone().unwrap_or_else(|| "没有匹配的模型".into())
                    }
                })
            })
            .unwrap_or_else(|| "未连接工作区".into());
        let urls: Vec<_> = models
            .iter()
            .take(12)
            .filter_map(|m| m.icon.clone())
            .filter(|url| {
                self.owner
                    .upgrade()
                    .is_some_and(|owner| !owner.read(cx).controls.icons.contains_key(url))
            })
            .collect();
        if !urls.is_empty() {
            let owner = self.owner.clone();
            w.defer(cx, move |_, cx| {
                let _ = owner.update(cx, |s, cx| s.load_selector_icons(urls, cx));
            });
        }
        let count = models.len();
        let rows = models.clone();
        let owner = cx.weak_entity();
        let list = uniform_list("model-options", count, move |range, _, cx| {
            owner
                .update(cx, |s, cx| {
                    range
                        .map(|i| s.row(&rows[i], i, cx).into_any_element())
                        .collect()
                })
                .unwrap_or_default()
        })
        .track_scroll(&self.scroll)
        .h(px((count.max(1) as f32 * 32.).min(320.)));
        let width = (f32::from(w.viewport_size().width) - 40.).min(580.);
        let compact = self
            .owner
            .upgrade()
            .is_some_and(|owner| owner.read(cx).controls.compact);
        let mut panel = v_flex()
            .when(compact, |view| view.w_full())
            .when(!compact, |view| view.w(px(width.min(384.))))
            .min_w_0()
            .gap_2()
            .p_2()
            .child(Input::new(&self.query).aria_label("搜索模型").h(px(32.)))
            .when(count == 0, |p| {
                p.child(div().p_4().text_sm().text_color(c.muted_fg).child(message))
            })
            .when(count > 0, |p| p.child(list));
        if let Some(model) = models.get(self.active) {
            panel = panel.child(
                div()
                    .border_t_1()
                    .border_color(c.border)
                    .pt_2()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(model.description.clone()),
            );
            if let Some(owner) = self.owner.upgrade() {
                let workspace = owner.read(cx);
                let mut selection = workspace.selector_selection();
                selection.values.insert("model".into(), model.id.clone());
                let settings = workspace.controls.settings(&self.scope, &selection);
                let mut options = h_flex().flex_wrap().gap_1();
                for setting in settings
                    .into_iter()
                    .filter(|s| s.id != "mode" && s.id != "collaboration_mode")
                {
                    options = options.child(crate::selector_ui::setting_button(
                        setting,
                        (self.owner.clone(), self.scope.clone()),
                        model.id
                            != workspace
                                .selector_selection()
                                .values
                                .get("model")
                                .cloned()
                                .unwrap_or_default(),
                        cx,
                    ));
                }
                panel = panel.child(options);
            }
        }
        div()
            .id("native-model-picker")
            .on_key_down(cx.listener(Self::key))
            .child(panel)
    }
}
