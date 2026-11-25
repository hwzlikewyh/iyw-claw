use super::*;
use gpui_kit::component::{switch::Switch, Icon, IconName};

impl ModelPicker {
    fn list(&self, rows: Vec<groups::Row>, cx: &mut Context<Self>) -> impl IntoElement {
        let count = rows.len();
        let owner = cx.weak_entity();
        uniform_list("model-options", count, move |range, _, cx| {
            owner
                .update(cx, |s, cx| {
                    range
                        .map(|i| match &rows[i] {
                            groups::Row::Header(label) => div()
                                .h(rems(2.))
                                .px_2()
                                .pt_2()
                                .text_xs()
                                .text_color(Colors::get(cx).muted_fg)
                                .child(label.clone())
                                .into_any_element(),
                            groups::Row::Model(model) => s.row(model, i, cx).into_any_element(),
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
        .track_scroll(&self.scroll)
        .h(rems((count.max(1) as f32 * 2.).min(20.)))
    }
    fn fast_toggle(&self, cx: &mut Context<Self>) -> Option<Div> {
        let owner = self.owner.upgrade()?;
        let workspace = owner.read(cx);
        let choice = workspace.selector_selection();
        let model = workspace
            .controls
            .catalogs
            .get(&self.scope.0)?
            .models
            .iter()
            .find(|m| Some(&m.id) == choice.values.get("model"))?;
        let option = self
            .model_settings(model, cx)
            .into_iter()
            .find(|s| matches!(s.id.as_str(), "fast" | "fast-mode" | "fast_mode"))?;
        let (model, id) = (model.id.clone(), option.id);
        let colors = Colors::get(cx);
        Some(
            h_flex()
                .w_full()
                .px_3()
                .py_3()
                .gap_2()
                .border_b_1()
                .border_color(colors.primary.opacity(0.1))
                .child(
                    Icon::from(gpui_kit::assets::IconName::Zap)
                        .size(px(16.))
                        .text_color(colors.muted_fg),
                )
                .child(div().flex_1().text_sm().child("快速模式"))
                .child(
                    Switch::new("model-fast-mode")
                        .accessibility_label("快速模式")
                        .checked(option.current == "on")
                        .on_click(cx.listener(move |s, value, w, cx| {
                            s.choose_behavior(
                                model.clone(),
                                (id.clone(), if *value { "on" } else { "off" }.into()),
                                w,
                                cx,
                            )
                        })),
                ),
        )
    }
    fn status(&self, cx: &App) -> String {
        self.owner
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
            .unwrap_or_else(|| "未连接工作区".into())
    }
}

impl Render for ModelPicker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::get(cx);
        let rows = self.rows(cx);
        let width = (f32::from(w.viewport_size().width) - 32.).min(336.);
        let viewport = f32::from(w.viewport_size().width);
        let compact = viewport < 640.;
        let list = self.list(rows.clone(), cx);
        let main = behavior::surface(colors)
            .w(px(width))
            .overflow_hidden()
            .children(self.fast_toggle(cx))
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(colors.primary.opacity(0.1))
                    .child(
                        Icon::new(IconName::Search)
                            .size(px(16.))
                            .text_color(colors.muted_fg),
                    )
                    .child(
                        Input::new(&self.query)
                            .aria_label("搜索模型")
                            .appearance(false)
                            .bordered(false)
                            .h(px(20.)),
                    ),
            )
            .when(rows.is_empty(), |s| {
                s.child(
                    div()
                        .px_3()
                        .py_6()
                        .text_sm()
                        .text_color(colors.muted_fg)
                        .child(self.status(cx)),
                )
            })
            .when(!rows.is_empty(), |s| s.child(div().p_1().child(list)));
        self.panes(main, width, compact, w, cx)
    }
}

impl ModelPicker {
    fn panes(
        &mut self,
        main: Div,
        width: f32,
        compact: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let compact = compact
            || self
                .owner
                .upgrade()
                .is_some_and(|o| o.read(cx).controls.compact);
        let max_height = (f32::from(w.viewport_size().height) * 0.6).min(460.);
        let columns = h_flex()
            .id("native-model-picker")
            .items_start()
            .gap_1()
            .on_key_down(cx.listener(Self::key));
        let mut root = if compact {
            columns
                .flex_col()
                .w_full()
                .max_h(px(max_height))
                .overflow_y_scroll()
        } else {
            columns
        };
        root = root.child(main.when(compact, |v| v.w_full()).flex_shrink_0());
        if let Some(model) = self.preview_model(cx) {
            let details = self.details(&model, cx);
            let values = self.values(&model, cx);
            let inline = compact || f32::from(w.viewport_size().width) < width + 244. + 184. + 16.;
            let mut panes = h_flex()
                .items_start()
                .gap_1()
                .when(inline, |v| v.flex_col());
            panes = panes.child(details.when(compact, |v| v.w_full()));
            if let Some(values) = values {
                panes = panes.child(values.when(inline, |v| v.w_full()));
            }
            root = root.child(panes.when(compact, |v| v.w_full()));
        }
        root.into_any_element()
    }
}
