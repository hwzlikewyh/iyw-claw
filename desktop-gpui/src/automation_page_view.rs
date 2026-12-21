use super::*;
use gpui_kit::base::Button;

impl Automations {
    pub(super) fn button(&self, key: &'static str, label: &str, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        Button::new(key)
            .accessibility_label(label.to_owned())
            .flex()
            .items_center()
            .justify_center()
            .h(px(32.))
            .px_3()
            .rounded_full()
            .text_xs()
            .text_color(c.foreground)
            .hover(move |b| b.bg(c.muted))
            .focus_visible(move |b| b.shadow(vec![
                BoxShadow::new(px(0.), px(0.), c.primary.opacity(0.48)).spread_radius(px(2.)),
            ]))
            .disabled(self.busy)
            .styles(|styles| styles.disabled(|s| s.opacity(0.5)))
            .child(text(label.to_owned()))
    }
    fn page_content(&self, (width, w): (Pixels, &mut Window), cx: &mut Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut content = v_flex()
            .w_full()
            .max_w(px(1530.))
            .px(px(if width < px(760.) {
                17.
            } else if width < px(1200.) {
                24.
            } else {
                32.
            }))
            .pt(px(if width < px(1200.) { 16. } else { 18. }))
            .pb_10();
        if let Some(editor) = &self.editor {
            return content.h_full().child(editor.clone());
        }
        if matches!(self.screen, Screen::Tasks | Screen::Runs) {
            content = content.child(self.heading(cx));
        }
        content = content
            .when_some(self.error.clone(), |v, e| {
                v.child(div().mb_4().text_color(c.danger()).child(text(e)))
            })
            .when_some(self.notice.clone(), |v, n| {
                v.child(div().mb_4().text_xs().text_color(c.muted_fg).child(text(n)))
            });
        content = content.child(match self.screen {
            Screen::Tasks => self.tasks_view(w, cx),
            Screen::Runs => self.history_view(false, cx),
            Screen::Detail(_) => self.detail_view(cx),
            Screen::Gallery => self.gallery_view(w, cx),
        });
        content
    }
    fn heading(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let tabs = h_flex()
            .id("automation-sections").role(Role::TabList).aria_label("定时任务视图")
            .gap(px(28.))
            .flex_1()
            .child(self.page_tab(("automation-tasks", "定时任务", Screen::Tasks), cx))
            .child(self.page_tab(("automation-runs", "运行记录", Screen::Runs), cx));
        h_flex()
            .flex_wrap()
            .gap(px(14.))
            .min_h(px(70.))
            .mb_6()
            .border_b_1()
            .border_color(c.border)
            .child(tabs)
            .child(
                self.button("new-automation", "新建自动化", cx)
                    .bg(c.primary)
                    .hover(move |v| v.bg(c.primary.opacity(0.9)))
                    .text_color(white())
                    .flex_row_reverse()
                    .gap_1()
                    .child(
                        gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Plus)
                            .size(px(14.)),
                    )
                    .on_click(cx.listener(|s, _, _, cx| s.open_gallery(cx))),
            )
    }
    fn page_tab(
        &self,
        (key, label, screen): (&'static str, &'static str, Screen),
        cx: &Context<Self>,
    ) -> Button {
        use gpui_kit::{assets::IconName, component::Icon};
        let c = Colors::get(cx);
        let active = self.screen == screen;
        Button::new(key)
            .role(Role::Tab)
            .selected(active)
            .accessibility_label(label)
            .hover(move |v| v.text_color(c.foreground))
            .focus_visible(move |v| v.text_color(c.primary_text()).border_color(c.primary))
            .flex()
            .items_center()
            .gap_2()
            .h(px(70.))
            .px_0()
            .text_size(px(15.))
            .text_color(if active { c.foreground } else { c.muted_fg })
            .when(active, |b| b.font_weight(FontWeight::SEMIBOLD))
            .border_b_2()
            .border_color(if active {
                c.primary
            } else {
                transparent_black()
            })
            .child(
                Icon::from(if screen == Screen::Tasks {
                    IconName::CalendarClock
                } else {
                    IconName::Clock
                })
                .size(px(16.)),
            )
            .child(text(label))
            .when(screen == Screen::Tasks, |b| {
                b.child(
                    div()
                        .px(px(5.))
                        .rounded(px(4.))
                        .bg(c.muted)
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(10.))
                        .text_color(c.muted_fg)
                        .child(self.tasks.len().to_string()),
                )
            })
            .on_click(cx.listener(move |s, _, w, cx| s.change_screen(screen, w, cx)))
    }

    fn tasks_view(&self, _w: &Window, cx: &Context<Self>) -> Div {
        let search = self.search.read(cx).value().to_lowercase();
        let folder = self.filters[2].parse::<i64>().ok();
        let tasks: Vec<_> = self
            .tasks
            .iter()
            .filter(|t| {
                self.enabled.is_none_or(|e| t["enabled"] == e)
                    && s(t, "name").to_lowercase().contains(&search)
                    && (self.filters[2].is_empty()
                        || folder.is_some() && t["root_folder_id"].as_i64() == folder)
            })
            .collect();
        let cols = if self.width < px(760.) {
            1
        } else if self.width < px(1200.) {
            2
        } else {
            3
        };
        let mut grid = div().grid().grid_cols(cols).gap_5();
        for task in tasks.iter() {
            grid = grid.child(self.task_card(task, cx));
        }
        v_flex()
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(14.))
                    .mb_6()
                    .child(self.task_segments(cx))
                    .child(self.filters_view(cx)),
            )
            .child(grid)
            .when(tasks.is_empty(), |v| {
                v.child(div().py_8().child(text(if self.loading {
                    "正在读取定时任务…"
                } else {
                    "没有符合条件的定时任务"
                })))
            })
    }
    fn detail_view(&self, cx: &Context<Self>) -> Div {
        let colors = Colors::get(cx);
        let back = h_flex().child(
            self.button("back-automations", "返回定时任务", cx)
                .flex_row_reverse()
                .gap_1()
                .px_2()
                .ml_neg_2()
                .text_color(colors.muted_fg)
                .child(gpui_kit::component::Icon::from(gpui_kit::assets::IconName::ArrowLeft).size(px(14.)))
                .on_click(cx.listener(|s, _, w, cx| s.change_screen(Screen::Tasks, w, cx))),
        );
        let Some(task) = self.selected_task() else {
            return v_flex().child(back).child(text("任务已被删除，请刷新列表"));
        };
        v_flex()
            .w_full()
            .max_w(px(1150.))
            .gap_6()
            .child(back)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text(s(task, "name").to_owned())),
                    )
                    .child(self.task_actions(task, cx)),
            )
            .child(self.task_summary(task, cx))
            .child(self.history_view(true, cx))
    }
}
impl Render for Automations {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let width = if self.width > px(0.) {
            self.width
        } else {
            w.viewport_size().width
        };
        let owner = cx.weak_entity();
        let measure = canvas(
            move |bounds, _, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.width != bounds.size.width {
                        s.width = bounds.size.width;
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let content = self.page_content((width, w), cx);

        div()
            .relative()
            .size_full()
            .bg(c.background.blend(c.muted.opacity(0.35)))
            .text_color(c.foreground)
            .font(crate::dialog_controls::font())
            .child(measure)
            .child(
                div()
                    .id("automations-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .flex()
                    .justify_center()
                    .child(content),
            )
            .children(self.confirmation_view(cx))
            .children(self.notification_view(cx))
            .into_any_element()
    }
}
