use super::appearance_page::{description, section, segment, segments, title};
use super::*;
use crate::appearance::Preferences;
use crate::sidebar_tree::ViewOptions;
use gpui_kit::{assets::IconName, component::switch::Switch};
impl Settings {
    pub(super) fn sidebar_appearance(
        &self,
        prefs: Preferences,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let first = h_flex()
            .justify_between()
            .px_4()
            .py_3()
            .gap_4()
            .child(
                v_flex()
                    .min_w_0()
                    .child(title("显示已完成会话"))
                    .child(description(
                        "开启后，已完成的会话仍会保留在左侧会话列表中。",
                        c,
                    )),
            )
            .child(
                Switch::new("show-completed")
                    .label("显示已完成会话")
                    .checked(prefs.sidebar.show_completed)
                    .on_click(cx.listener(|s, value, w, cx| {
                        let mut prefs = Preferences::selected(cx);
                        prefs.sidebar.show_completed = *value;
                        s.apply(prefs, w, cx);
                    })),
            );
        let sort = self.sidebar_choice(
            ("排序方式", "控制文件夹和聊天区域内会话的排列顺序。"),
            (["按创建时间", "按更新时间"], !prefs.sidebar.created_first),
            width,
            cx,
        );
        let order = self.sidebar_choice(
            ("区域顺序", "选择文件夹区域和聊天区域在侧边栏中的上下顺序。"),
            (["文件夹在上", "聊天在上"], prefs.sidebar.chats_first),
            width,
            cx,
        );
        section(
            "侧边栏",
            "调整会话列表的显示、排序和分区顺序。",
            IconName::PanelLeft,
            v_flex().child(first).child(
                v_flex()
                    .px_4()
                    .py_3()
                    .gap_4()
                    .border_t_1()
                    .border_color(c.border)
                    .child(sort)
                    .child(order),
            ),
            c,
        )
    }
    fn sidebar_choice(
        &self,
        (label, hint): (&'static str, &'static str),
        (options, second): ([&'static str; 2], bool),
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let mut group = segments(c);
        for (index, option) in options.into_iter().enumerate() {
            group = group.child(
                segment(option, (index == 1) == second, c, cx)
                    .child(option)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        let prefs = Preferences::selected(cx);
                        let sidebar = if label == "排序方式" {
                            ViewOptions {
                                created_first: index == 0,
                                ..prefs.sidebar
                            }
                        } else {
                            ViewOptions {
                                chats_first: index == 1,
                                ..prefs.sidebar
                            }
                        };
                        s.apply(Preferences { sidebar, ..prefs }, w, cx);
                    })),
            );
        }
        h_flex()
            .justify_between()
            .flex_wrap()
            .gap_3()
            .px_4()
            .py_3()
            .child(v_flex().child(title(label)).child(description(hint, c)))
            .child(div().w(rems((width - 6.).min(18.))).child(group))
    }
}
