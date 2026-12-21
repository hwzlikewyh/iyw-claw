use super::*;
use gpui_kit::{base::Button, component::{ActiveTheme, Icon}};

#[derive(Clone, Copy)]
pub(super) struct Section {
    pub key: &'static str,
    group: &'static str,
    title: &'static str,
    icon: &'static str,
}
const SECTIONS: [Section; 12] = [
    Section {
        key: "appearance",
        group: "个性化",
        title: "外观",
        icon: "Palette",
    },
    Section {
        key: "general",
        group: "个性化",
        title: "常规",
        icon: "SlidersHorizontal",
    },
    Section {
        key: "agents",
        group: "AI 与模型",
        title: "智能体",
        icon: "Bot",
    },
    Section {
        key: "skills",
        group: "AI 与模型",
        title: "技能包",
        icon: "Package",
    },
    Section {
        key: "quick-messages",
        group: "效率工具",
        title: "快捷消息",
        icon: "MessageSquareText",
    },
    Section {
        key: "shortcuts",
        group: "效率工具",
        title: "快捷键",
        icon: "Keyboard",
    },
    Section {
        key: "user-memory",
        group: "效率工具",
        title: "用户记忆",
        icon: "Brain",
    },
    Section {
        key: "chat-channels",
        group: "集成",
        title: "消息渠道",
        icon: "SendHorizontal",
    },
    Section {
        key: "performance",
        group: "系统",
        title: "性能监控",
        icon: "Activity",
    },
    Section {
        key: "usage",
        group: "系统",
        title: "用量",
        icon: "BarChart3",
    },
    Section {
        key: "system",
        group: "系统",
        title: "系统",
        icon: "Settings",
    },
    Section {
        key: "runtime-environment",
        group: "系统",
        title: "运行环境",
        icon: "Wrench",
    },
];
impl Section {
    fn label(&self)->&'static str{
        if !crate::native_language::english(){return self.title;}
        crate::native_language::label("SettingsShell",&["nav",&self.key.replace('-',"_")]).unwrap_or(self.title)
    }
    fn group_label(&self)->&'static str{
        let key=match self.group{"个性化"=>"personalization","AI 与模型"=>"aiModels","效率工具"=>"productivity","集成"=>"integrations",_=>"system"};
        crate::native_language::label("SettingsShell",&["navGroups",key]).unwrap_or(self.group)
    }

    pub fn from_key(key: &str) -> Self {
        SECTIONS
            .iter()
            .copied()
            .find(|s| s.key == key)
            .unwrap_or(SECTIONS[0])
    }
}
pub(super) fn glyph(name: &str, size: f32) -> Icon {
    let data: &'static [u8] = match name {
        "Palette" => include_bytes!("../assets/settings/Palette.svg"),
        "SlidersHorizontal" => include_bytes!("../assets/settings/SlidersHorizontal.svg"),
        "Bot" => include_bytes!("../assets/settings/Bot.svg"),
        "Package" => include_bytes!("../assets/settings/Package.svg"),
        "MessageSquareText" => include_bytes!("../assets/settings/MessageSquareText.svg"),
        "Keyboard" => include_bytes!("../assets/settings/Keyboard.svg"),
        "Brain" => include_bytes!("../assets/settings/Brain.svg"),
        "SendHorizontal" => include_bytes!("../assets/settings/SendHorizontal.svg"),
        "Activity" => include_bytes!("../assets/settings/Activity.svg"),
        "BarChart3" => include_bytes!("../assets/settings/BarChart3.svg"),
        "Settings" => include_bytes!("../assets/settings/Settings.svg"),
        "Wrench" => include_bytes!("../assets/settings/Wrench.svg"),
        "ArrowLeft" => include_bytes!("../assets/settings/ArrowLeft.svg"),
        "Menu" => include_bytes!("../assets/settings/Menu.svg"),
        "Search" => include_bytes!("../assets/settings/Search.svg"),
        "ChevronDown" => include_bytes!("../assets/settings/ChevronDown.svg"),
        "RefreshCw" => include_bytes!("../assets/settings/RefreshCw.svg"),
        "Power" => include_bytes!("../assets/settings/Power.svg"),
        _ => include_bytes!("../assets/settings/Settings.svg"),
    };
    crate::sidebar_controls::icon(data, size)
}
impl Settings {
    fn nav_list(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let value = self.search.read(cx).value();
        let query = value.trim().to_lowercase();
        let mut list = v_flex().pb_1();
        let mut group = "";
        for section in SECTIONS {
            if !query.is_empty() && !section.label().to_lowercase().contains(&query) {
                continue;
            }
            if group != section.group && !group.is_empty() {
                list = list.child(div().h(px(2.)).flex_shrink_0());
            }
            if query.is_empty() && group != section.group {
                list = list.child(
                    div()
                        .px_2()
                        .pt(px(2.))
                        .line_height(px(24.))
                        .pb_1()
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.muted_fg.opacity(0.5))
                        .child(text(section.group_label())),
                );
            }
            group = section.group;
            list = list.child(self.nav_button(section, cx));
        }
        if group.is_empty() {
            list = list.child(
                div()
                    .px_2()
                    .py_6().text_center()
                    .text_xs()
                    .text_color(c.muted_fg.opacity(0.5))
                    .child(text(crate::native_language::label("SettingsShell",&["searchEmpty"]).unwrap_or("未找到匹配项"))),
            );
        }
        list
    }

    fn nav_search(&self, focused: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        div()
            .relative()
            .px_2()
            .pb_1()
            .child(Styled::h(
                Input::new(&self.search)
                    .aria_label(crate::native_language::label("SettingsShell",&["searchPlaceholder"]).unwrap_or("搜索设置..."))
                    .cleanable(true).pl(px(28.)).pr_3()
                    .text_xs()
                    .rounded(px(8.))
                    .focus_bordered(false)
                    .border_color(if focused { c.border } else { transparent_black() })
                    .bg(if focused { c.background } else { c.muted.opacity(0.5) })
                    .when(focused, |v| v.shadow(vec![
                        BoxShadow::new(px(0.), px(0.), c.primary.opacity(0.3)).spread_radius(px(1.))
                    ])),
                px(28.),
            ))
            .child(
                div()
                    .absolute()
                    .left(px(18.))
                    .top(px(7.))
                    .child(glyph("Search", 14.).text_color(c.muted_fg.opacity(0.5))),
            )
    }

    pub(super) fn nav(&self, drawer: bool, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let focused = self.search.read(cx).focus_handle(cx).is_focused(w);
        v_flex()
            .w(px(if drawer { 260. } else { 208. }))
            .h_full()
            .flex_shrink_0()
            .bg(if drawer {cx.theme().popover} else {c.background})
            .border_r_1()
            .border_color(c.border)
            .px(px(if drawer { 12. } else { 8. }))
            .py(px(12.))
            .gap_1()
            .child(self.nav_search(focused, cx))
            .child(
                div()
                    .id("settings-nav-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.nav_list(cx)),
            )
            .child(self.return_button(cx))
    }

    fn return_button(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        div().border_t_1().border_color(c.border).pt_2().child(
            Button::new("settings-return")
                .accessibility_label(crate::native_language::label("SettingsShell",&["backToWorkspace"]).unwrap_or("返回主界面"))
                .w_full()
                .h(px(32.))
                .flex()
                .items_center()
                .justify_start()
                .gap(px(6.))
                .px_2()
                .rounded_full()
                .text_sm().font_weight(FontWeight::MEDIUM)
                .text_color(c.muted_fg)
                .hover(move |b| b.bg(c.muted).text_color(c.foreground))
                .focus_visible(move |b| b.bg(c.muted).text_color(c.foreground))
                .child(glyph("ArrowLeft", 14.))
                .child(text(crate::native_language::label("SettingsShell",&["backToWorkspace"]).unwrap_or("返回主界面")))
                .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
        )
    }

    fn nav_button(&self, section: Section, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let active = section.key == self.section.key;
        let base = if self.drawer { cx.theme().popover } else { c.background };
        let (rest, hover) = if active {
            (cx.theme().secondary, base.blend(cx.theme().secondary.opacity(0.8)))
        } else {
            (base, base.blend(c.muted.opacity(if c.dark { 0.5 } else { 1. })))
        };
        let tab = Button::new(section.key)
            .accessibility_label(section.label())
            .selected(active)
            .w_full()
            .h(px(32.))
            .flex()
            .items_center()
            .justify_start()
            .gap(px(6.))
            .px_2()
            .rounded_full()
            .text_sm().font_weight(FontWeight::MEDIUM)
            .when(active, |b| b.bg(cx.theme().secondary).text_color(cx.theme().secondary_foreground))
            .active(move |v| v.bg(c.primary.opacity(0.12)).text_color(c.primary_text()))
            .focus_visible(move|b|b.shadow(vec![BoxShadow::new(px(0.),px(0.),c.primary.opacity(0.5)).spread_radius(px(3.))]))
            .child(glyph(section.icon, 14.).text_color(if active {
                c.foreground
            } else {
                c.muted_fg.opacity(0.7)
            }))
            .child(div().min_w_0().truncate().child(text(section.label())))
            .tooltip(move |w,cx|gpui_kit::component::tooltip::Tooltip::new(section.label()).build(w,cx))
            .on_click(cx.listener(move |s, _, w, cx| {
                if s.section.key != section.key {
                    s.activate(section, w, cx);
                } else if s.drawer {
                    s.toggle_drawer(w,cx);
                }
            }));
        crate::control_motion::tint(tab, rest, hover)
    }
}
