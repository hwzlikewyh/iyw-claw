use super::*;
use gpui_kit::base::ElementExt;
use gpui_kit::component::input::{Enter, MoveDown, MoveEnd, MoveHome, MoveUp};
use gpui_kit::component::{switch::Switch, Icon, IconName, Sizable, scroll::ScrollableElement};

impl ModelPicker {
    fn list(&self, rows: Rc<Vec<Row>>, (compact, height): (bool, Pixels), cx: &mut Context<Self>) -> impl IntoElement {
        let count = rows.len();
        let row_height = row_height(compact);
        let active = self.active_row(&rows);
        let owner = cx.weak_entity();
        uniform_list("model-options", count, move |range, _, cx| {
            owner
                .update(cx, |s, cx| {
                    range
                        .map(|i| match &rows[i] {
                            Row::Header(label) => div()
                                .when(i > 0, |row| row.border_t_1().border_color(Colors::get(cx).border))
                                .w_full().h(rems(row_height)).truncate()
                                .px_2().flex().items_center()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(Colors::get(cx).muted_fg)
                                .child(label.clone())
                                .into_any_element(),
                            Row::Group(group) => s.group_row(group, (i, active == Some(i), compact), cx).into_any_element(),
                            Row::Model(model) => {
                                let boundary = i > 0 && match &rows[i - 1] {
                                    Row::Group(_) => true,
                                    Row::Model(prev) => prev.display_group != model.display_group,
                                    Row::Header(_) => false,
                                };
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
    fn search(&self, cx: &Context<Self>) -> Div {
        let colors = Colors::get(cx);
        h_flex()
            .px_3().py_2().gap_2().flex_shrink_0()
            .border_b_1().border_color(colors.primary.opacity(0.1))
            .capture_action(cx.listener(|s, _: &MoveDown, w, cx| s.key("down", w, cx)))
            .capture_action(cx.listener(|s, _: &MoveUp, w, cx| s.key("up", w, cx)))
            .capture_action(cx.listener(|s, _: &MoveHome, w, cx| s.key("home", w, cx)))
            .capture_action(cx.listener(|s, _: &MoveEnd, w, cx| s.key("end", w, cx)))
            .capture_action(cx.listener(|s, action: &Enter, w, cx| {
                if action.shift || action.secondary { cx.propagate(); } else { s.key("enter", w, cx); }
            }))
            .child(Icon::new(IconName::Search).size(px(16.)).text_color(colors.muted_fg))
            .child(Input::new(&self.query)
                .flex_1().min_w_0().px_0().py_0().text_sm()
                .aria_label("搜索模型").appearance(false).bordered(false).xsmall())
    }
    fn fast_toggle(&self, cx: &mut Context<Self>) -> Option<Div> {
        let owner = self.owner.upgrade()?;
        let workspace = owner.read(cx);
        let model = workspace
            .controls
            .catalogs
            .get(&self.scope.0)?
            .models
            .iter()
            .find(|m| Some(&m.id) == self.revision.values.get("model"))?;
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
        let error = self.owner.upgrade().and_then(|owner| {
            let controls = &owner.read(cx).controls;
            let failed = self.member.is_none() && controls.failed_model.is_some();
            controls.routes.error.or_else(|| failed.then_some("模型切换失败，请重新选择。"))
        });
        let reserved = w.rem_size() * (if fast.is_some() { 8. } else { 5. })
            + if error.is_some() { w.rem_size() * 2.25 } else { px(0.) };
        let maximum = if compact {
            // 给详情标题留出一行，长列表与下方详情分别滚动。
            compact_height(w) - reserved - w.rem_size() * 3.75
        } else {
            w.viewport_size().height - reserved - px(36.)
        };
        let row = w.rem_size() * row_height(compact);
        let room = maximum.min(w.rem_size() * 20.);
        let visible = (f32::from(room) / f32::from(row)).floor().max(1.);
        let height = row * (rows.len() as f32).min(visible);
        let list = self.list(rows, (compact, height), cx);
        let main = behavior::surface(colors)
            .rounded(px(16.))
            .w(px(width))
            .overflow_hidden()
            .children(fast)
            .child(self.search(cx))
            .when_some(error, |v, error| v.child(div().id("picker-error").role(Role::Status)
                .aria_label(error).px_3().py_2().text_xs().text_color(colors.danger()).child(error)))
            .when(empty, |s| s.child(self.empty_models(cx)))
            .when(!empty, |s| s.child(div().id("model-list").role(Role::ListBox).aria_label("可选模型")
                .relative().p_1().child(list).vertical_scrollbar(&self.scroll)))
            .child(route_groups::edit_link(colors));
        self.panes((main, compact), w, cx)
    }
}

impl ModelPicker {
    fn panes(
        &mut self,
        (main, compact): (Div, bool),
        w: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut root = h_flex().id("native-model-picker").items_start().gap_1()
            .when(compact, |v| v.flex_col().w_full().h(compact_height(w)));
        let summary = self.group_summary(cx);
        let showing_group = summary.is_some();
        let measured = self.main_bounds.clone();
        let owner = cx.weak_entity();
        let has_detail = showing_group || self.preview.is_some();
        let panel = main.when(compact, |v| v.w_full()).flex_shrink_0();
        root = root.child(panel.on_prepaint(move |bounds, w, _| {
            if measured.replace(bounds) != bounds && !compact && has_detail {
                w.on_next_frame(move |_, cx| {
                    let _ = owner.update(cx, |_, cx| cx.notify());
                });
            }
        }));
        if !compact {
            root = root.on_mouse_down_out(cx.listener(Self::outside));
        }
        self.detail_bounds.set(Bounds::default());
        let contents = summary.map(|card| (card, None)).or_else(|| {
            let model = self.preview_model(cx)?;
            Some((self.details(&model, cx), self.values(&model, cx)))
        });
        let mut stacked = compact;
        if let Some(content) = contents {
            let (detail, stack) = self.detail_panel(content, (compact, showing_group), w);
            root = root.child(detail);
            stacked = stack;
        }
        root.when(stacked, |v| v.flex_col().relative().max_h(compact_height(w))
            .overflow_y_scroll().track_scroll(&self.stack_scroll).vertical_scrollbar(&self.stack_scroll))
            .into_any_element()
    }

    fn outside(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.main_bounds.get().contains(&event.position) || self.detail_bounds.get().contains(&event.position) {
            return;
        }
        let popup = self.popup.clone();
        w.defer(cx, move |w, cx| {
            let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
        });
    }

    fn detail_panel(
        &self,
        (details, values): (Div, Option<Div>),
        (compact, showing_group): (bool, bool),
        w: &Window,
    ) -> (AnyElement, bool) {
        let bounds = self.main_bounds.get();
        let margin = w.rem_size() * 0.5;
        let gap = w.rem_size() * 0.25;
        let detail_width = w.rem_size() * 15.;
        let right = w.viewport_size().width - bounds.right() - margin;
        let left = bounds.left() - margin;
        let open_right = right >= detail_width + gap;
        let stack = compact || (!open_right && left < detail_width + gap);
        let room = if open_right { right } else { left };
        let values_width = w.rem_size() * if self.channels_open() { 18. } else { 11. };
        let inline = stack || room < detail_width + values_width + gap * 2.;
        let panes = h_flex().items_start().gap_1()
            .when(inline, |v| v.flex_col())
            .when(!open_right && !inline, |v| v.flex_row_reverse())
            .child(details.when(stack, |v| v.w_full()))
            .children(values.map(|v| v.when(inline, |v| v.w_full())));
        if stack {
            return (panes.w_full().flex_shrink_0().into_any_element(), true);
        }
        if bounds.size.width == px(0.) {
            return (div().into_any_element(), false);
        }
        let x = if open_right { bounds.right() } else { bounds.left() };
        let top = if showing_group { bounds.top() } else {
            self.hover_top.unwrap_or(bounds.top()).max(bounds.top()).min(bounds.bottom())
        };
        let measured = self.detail_bounds.clone();
        let layer = panes.id("model-details").occlude().px(gap)
            .max_h(w.viewport_size().height - margin * 2.).overflow_y_scroll()
            .on_prepaint(move |b, _, _| measured.set(b));
        let anchor = if open_right { Anchor::TopLeft } else { Anchor::TopRight };
        let floating = anchored().anchor(anchor).position(point(x, top))
            .snap_to_window_with_margin(margin).child(layer);
        (deferred(floating).with_priority(101).into_any_element(), false)
    }
}

fn compact_height(window: &Window) -> Pixels {
    (window.viewport_size().height * 0.6).min(px(384.))
}
