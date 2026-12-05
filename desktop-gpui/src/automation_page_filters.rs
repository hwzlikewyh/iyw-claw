use super::*;
use gpui_kit::component::{
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
    Disableable, Sizable,
};

impl Automations {
    fn filter_options(&self, index: usize) -> Vec<(String, String)> {
        let base: &[(&str, &str)] = match index {
            0 => &[
                ("", "全部状态"),
                ("running", "运行中"),
                ("succeeded", "成功"),
                ("failed", "失败"),
                ("cancelled", "已取消"),
                ("skipped", "已跳过"),
            ],
            1 => &[
                ("", "全部触发方式"),
                ("schedule", "按计划"),
                ("manual", "手动"),
                ("retry", "补跑"),
            ],
            2 => &[("", "所有文件夹")],
            _ => &[("", "全部任务")],
        };
        let mut options: Vec<_> = base
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        if index >= 2 {
            options.extend(
                (if index == 2 {
                    &self.folders
                } else {
                    &self.tasks
                })
                .iter()
                .map(|v| (id(v).to_string(), s(v, "name").to_string())),
            );
        }
        options
    }
    fn filter_menu(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let options = self.filter_options(index);
        let selected = self.filters[index].clone();
        let label = options
            .iter()
            .find(|(key, _)| *key == selected)
            .unwrap_or(&options[0])
            .1
            .clone();
        let owner = cx.weak_entity();
        Button::new(("automation-filter", index))
            .small()
            .outline()
            .label(label)
            .dropdown_caret(true)
            .h(px(32.))
            .rounded_full()
            .disabled(self.busy)
            .dropdown_menu(move |mut menu, _, _| {
                for (key, label) in &options {
                    let owner = owner.clone();
                    let key = key.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(key == selected)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    s.filters[index] = key.clone();
                                    s.filter_changed(cx);
                                });
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }
    pub(super) fn filters_view(&self, cx: &Context<Self>) -> Div {
        let mut row = h_flex().flex_wrap().gap_2().max_w_full();
        if !matches!(self.screen, Screen::Detail(_)) {
            row = row.child(
                div().w(px(188.)).child(Styled::h(
                    Input::new(&self.search)
                        .aria_label("搜索任务名称")
                        .prefix(
                            gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Search)
                                .size(px(14.)),
                        )
                        .text_xs(),
                    px(32.),
                )),
            );
        }
        if self.screen != Screen::Tasks {
            row = row
                .child(self.filter_menu(0, cx))
                .child(self.filter_menu(1, cx));
        }
        if !matches!(self.screen, Screen::Detail(_)) {
            row = row.child(self.filter_menu(2, cx));
        }
        if self.screen == Screen::Runs {
            row = row.child(self.filter_menu(3, cx));
        }
        if self.screen == Screen::Tasks {
            return row;
        }
        row.child(
            self.button(
                "refresh-automations",
                if self.loading {
                    "刷新中…"
                } else {
                    "刷新"
                },
                cx,
            )
            .disabled(self.loading || self.busy)
            .on_click(cx.listener(|s, _, _, cx| s.reload(cx))),
        )
    }
    pub(super) fn task_segments(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut row = h_flex()
            .gap(px(2.))
            .p(px(3.))
            .h(px(42.))
            .rounded(px(8.))
            .border_1()
            .border_color(c.border)
            .bg(c.muted);
        for (key, label, enabled) in [
            ("all-tasks", "全部", None),
            ("enabled-tasks", "已启用", Some(true)),
            ("disabled-tasks", "已暂停", Some(false)),
        ] {
            let count = self
                .tasks
                .iter()
                .filter(|t| enabled.is_none_or(|e| t["enabled"] == e))
                .count();
            row = row.child(
                self.button(key, label, cx)
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(c.muted_fg.opacity(0.6))
                            .child(count.to_string()),
                    )
                    .h(px(34.))
                    .px(px(11.))
                    .rounded(px(5.))
                    .when(self.enabled == enabled, |b| b.bg(c.background).shadow_sm())
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.enabled = enabled;
                        cx.notify();
                    })),
            );
        }
        row
    }
}
