use super::*;
use gpui_kit::base::ElementExt;
use gpui_kit::component::{switch::Switch, Icon, IconName, scroll::ScrollableElement};

impl ModelPicker {
    fn list(&self, rows: Vec<groups::Row>, (compact, height): (bool, Pixels), cx: &mut Context<Self>) -> impl IntoElement {
        let count = rows.len();
        let row_height = row_height(compact);
        let active = self.active_row(&rows);
        let owner = cx.weak_entity();
        uniform_list("model-options", count, move |range, _, cx| {
            owner
                .update(cx, |s, cx| {
                    range
                        .map(|i| match &rows[i] {
                            groups::Row::Header(label) => div()
                                .when(i > 0, |row| row.border_t_1().border_color(Colors::get(cx).border))
                                .h(rems(row_height))
                                .px_2().flex().items_center()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(Colors::get(cx).muted_fg)
                                .child(label.clone())
                                .into_any_element(),
                            groups::Row::Model(model) => {
                                let boundary = i > 0 && matches!(&rows[i - 1], groups::Row::Model(prev)
                                    if prev.display_group != model.display_group);
                                div().relative().child(s.row(model, (i, active == Some(i), compact), cx))
                                    .when(boundary, |row| row.child(div().absolute().left_0().right_0().top_0()
                                        .h(px(1.)).bg(Colors::get(cx).border)))
                                    .into_any_element()
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
        .track_scroll(&self.scroll)
        .h(height)
    }
    fn fast_toggle(&self, cx: &mut Context<Self>) -> Option<Div> {
        let owner = self.owner.upgrade()?;
        let workspace = owner.read(cx);
        let choice = self.selection(workspace);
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
        let width = f32::from((w.viewport_size().width - w.rem_size()).min(w.rem_size() * 21.));
        let viewport = f32::from(w.viewport_size().width);
        let compact = viewport < 640. || self.owner.upgrade().is_some_and(|o| o.read(cx).controls.compact);
        let empty = rows.is_empty();
        let fast = self.fast_toggle(cx);
        let reserved = w.rem_size() * if fast.is_some() { 7. } else { 4. };
        let maximum = if compact {
            (w.viewport_size().height * 0.6).min(px(384.)) - reserved
        } else {
            w.viewport_size().height - reserved - px(36.)
        };
        let height = (w.rem_size() * (rows.len() as f32 * row_height(compact)).min(20.))
            .min(maximum).max(w.rem_size() * row_height(compact));
        let list = self.list(rows, (compact, height), cx);
        let main = behavior::surface(colors)
            .w(px(width))
            .overflow_hidden()
            .children(fast)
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
                            .flex_1().min_w_0().px_0().py_0().text_sm()
                            .aria_label("搜索模型")
                            .appearance(false)
                            .bordered(false)
                            .h(px(20.)),
                    ),
            )
            .when(empty, |s| {
                s.child(
                    div()
                        .px_3()
                        .py_6()
                        .text_sm()
                        .text_color(colors.muted_fg)
                        .child(self.status(cx)),
                )
            })
            .when(!empty, |s| s.child(div().id("model-list").role(Role::ListBox).aria_label("可选模型")
                .relative().p_1().child(list).vertical_scrollbar(&self.scroll)));
        self.panes(main, compact, w, cx)
    }
}

impl ModelPicker {
    fn panes(
        &mut self,
        main: Div,
        compact: bool,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        let measured=self.main_bounds.clone();
        root = root.child(main.when(compact, |v| v.w_full()).flex_shrink_0().on_prepaint(move|b,_,_|measured.set(b)));
        if !compact{
            root=root.on_mouse_down_out(cx.listener(|s,event:&MouseDownEvent,w,cx|{
                if s.main_bounds.get().contains(&event.position) || (s.preview.is_some() && s.detail_bounds.get().contains(&event.position)){return;}
                let popup=s.popup.clone(); w.defer(cx,move|w,cx|{let _=popup.update(cx,|p,cx|p.dismiss(w,cx));});
            }));
        }
        if let Some(model) = self.preview_model(cx) {
            let details = self.details(&model, cx);
            let values = self.values(&model, cx);
            let bounds=self.main_bounds.get();
            let margin=w.rem_size()*0.5;
            let gap=w.rem_size()*0.25;
            let detail_width=w.rem_size()*15.;
            let right=w.viewport_size().width-bounds.right()-margin;
            let left=bounds.left()-margin;
            let open_right=right>=detail_width+gap;
            let stack=compact || (!open_right && left<detail_width+gap);
            let room=if open_right {right}else{left};
            let inline = stack || room < detail_width + w.rem_size()*11. + gap*2.;
            let mut panes = h_flex()
                .items_start()
                .gap_1()
                .when(inline, |v| v.flex_col());
            panes = panes.when(!open_right && !inline,|v|v.flex_row_reverse())
                .child(details.when(stack, |v| v.w_full()));
            if let Some(values) = values {
                panes = panes.child(values.when(inline, |v| v.w_full()));
            }
            if stack {return root.flex_col().max_h(px(max_height)).overflow_y_scroll().child(panes.w_full()).into_any_element();}
            let x=if open_right {bounds.right()}else{bounds.left()};
            let top=self.hover_top.unwrap_or(bounds.top()).max(bounds.top()).min(bounds.bottom());
            let measured=self.detail_bounds.clone();
            let layer=panes.id("model-details").occlude().px(gap)
                .on_prepaint(move|b,_,_|measured.set(b));
            root=root.child(deferred(anchored().anchor(if open_right{Anchor::TopLeft}else{Anchor::TopRight})
                .position(point(x,top)).snap_to_window_with_margin(margin).child(layer)).with_priority(101));
        }
        root.into_any_element()
    }
}
