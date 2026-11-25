use super::*;
use crate::appearance::{Appearance, Preferences, ZOOM_LEVELS};
use crate::appearance_palette::{Palette, PRESETS};
use gpui_kit::assets::IconName;
use gpui_kit::base::Button;
use gpui_kit::component::{
    button::Button as Trigger,
    menu::{DropdownMenu, PopupMenuItem},
    Icon,
};

pub(super) use super::appearance_controls::*;

const INTRO: &str = "选择浅色、深色或跟随系统主题，设置会自动保存。";

impl Settings {
    pub(super) fn apply(&self, prefs: Preferences, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self
            .workspace
            .update(cx, |s, cx| s.apply_preferences(prefs, w, cx));
        cx.notify();
    }

    pub(super) fn appearance_page(&self, w: &Window, cx: &Context<Self>) -> AnyElement {
        let prefs = Preferences::selected(cx);
        let c = Colors::get(cx);
        let rem = f32::from(w.rem_size());
        let window_width = f32::from(w.viewport_size().width);
        let sidebar = if window_width >= 768. { 208. } else { 0. };
        let available = (window_width - sidebar) / rem;
        let heading = v_flex()
            .gap(rems(0.375))
            .pb_1()
            .child(
                h_flex()
                    .gap(rems(0.625))
                    .child(
                        h_flex()
                            .size_7()
                            .justify_center()
                            .rounded_md()
                            .bg(c.muted)
                            .child(
                                Icon::from(IconName::Palette)
                                    .size_4()
                                    .text_color(c.muted_fg),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("外观"),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .line_height(relative(1.625))
                    .text_color(c.muted_fg)
                    .child(INTRO),
            );
        let body = v_flex()
            .gap_4()
            .p_4()
            .child(self.mode_row(prefs, available, cx))
            .child(self.palette_row(prefs, available, cx))
            .child(self.zoom_row(prefs, cx));
        div()
            .id("appearance-page")
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .gap_5()
                    .px_5()
                    .py_5()
                    .child(heading)
                    .child(section("主题外观", INTRO, IconName::Sun, body, c))
                    .child(self.sidebar_appearance(prefs, available, cx))
                    .child(self.conversation_appearance(cx))
                    .child(self.intelligent_appearance(cx))
                    .child(self.font_appearance(cx)),
            )
            .into_any_element()
    }

    fn mode_row(&self, prefs: Preferences, width: f32, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut group = segments(c);
        for (mode, label, icon) in [
            (Appearance::System, "跟随系统", IconName::Monitor),
            (Appearance::Light, "浅色", IconName::Sun),
            (Appearance::Dark, "深色", IconName::Moon),
        ] {
            group = group.child(
                segment(label, prefs.mode == mode, c, cx)
                    .gap_1p5()
                    .child(Icon::from(icon).size(rems(0.875)))
                    .child(label)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.apply(
                            Preferences {
                                mode,
                                ..Preferences::selected(cx)
                            },
                            w,
                            cx,
                        )
                    })),
            );
        }
        h_flex()
            .justify_between()
            .items_center()
            .flex_wrap()
            .gap_3()
            .px_4()
            .py_3()
            .child(title("主题模式"))
            .child(
                v_flex()
                    .min_w_0()
                    .w(rems((width - 6.).min(21.6)))
                    .items_end()
                    .gap_2()
                    .child(group)
                    .child(caption(
                        format!("当前生效主题：{}", if c.dark { "深色" } else { "浅色" }),
                        c,
                    )),
            )
    }

    fn palette_row(&self, prefs: Preferences, width: f32, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let columns = (((width - 4.5) / 8.).floor() as usize).clamp(1, PRESETS.len());
        let mut grid = v_flex().gap_2();
        for colors in PRESETS.chunks(columns) {
            let mut row = h_flex().w_full().gap_2();
            for color in colors {
                let label = name(color);
                let active = prefs.color == *color;
                let color = *color;
                let dot = Palette::get(color, false).token("primary", c.primary);
                row = row.child(
                    Button::new(SharedString::from(format!("theme-{color}")))
                        .accessibility_label(label.clone())
                        .selected(active)
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .justify_start()
                        .gap_2()
                        .rounded(px(8.))
                        .px_3()
                        .py_2()
                        .text_xs()
                        .border_1()
                        .border_color(c.border)
                        .hover(move |s| s.bg(c.muted))
                        .focus_visible(move |s| s.border_color(c.primary))
                        .when(active, |s| {
                            s.bg(c.panel.blend(c.primary.opacity(0.06)))
                                .border_color(c.primary)
                                .shadow_sm()
                        })
                        .child(
                            div()
                                .size_4()
                                .rounded_full()
                                .border_1()
                                .border_color(c.border)
                                .bg(dot),
                        )
                        .child(div().min_w_0().truncate().child(label))
                        .when(active, |s| {
                            s.child(
                                Icon::from(IconName::Check)
                                    .ml_auto()
                                    .size(rems(0.875))
                                    .text_color(c.primary),
                            )
                        })
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.apply(
                                Preferences {
                                    color,
                                    ..Preferences::selected(cx)
                                },
                                w,
                                cx,
                            )
                        })),
                );
            }
            for _ in colors.len()..columns {
                row = row.child(
                    div()
                        .flex_1()
                        .px_3()
                        .border_1()
                        .border_color(gpui_kit::transparent_black()),
                );
            }
            grid = grid.child(row);
        }
        v_flex()
            .pt_4()
            .border_t_1()
            .border_color(c.border)
            .child(title("主题颜色"))
            .child(
                description("选择按钮、强调色和高亮使用的色调。", c)
                    .mt_1()
                    .mb_3(),
            )
            .child(grid)
            .child(caption(format!("当前颜色：{}", name(prefs.color)), c).mt_3())
    }

    fn zoom_row(&self, prefs: Preferences, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let owner = cx.weak_entity();
        let current = prefs.zoom;
        let picker = Trigger::new("appearance-zoom")
            .outline()
            .rounded_full()
            .w(rems(11.))
            .h_9()
            .accessibility_label("窗口缩放")
            .label(zoom_label(current))
            .child(Icon::from(IconName::ChevronDown).size_4())
            .dropdown_menu(move |mut menu, _, _| {
                for zoom in ZOOM_LEVELS {
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(zoom_label(zoom))
                            .checked(zoom == current)
                            .on_click(move |_, w, cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    s.apply(
                                        Preferences {
                                            zoom,
                                            ..Preferences::selected(cx)
                                        },
                                        w,
                                        cx,
                                    )
                                });
                            }),
                    );
                }
                menu
            });
        v_flex()
            .pt_4()
            .border_t_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .child(v_flex().child(title("窗口缩放")).child(description(
                        "整体放大或缩小界面，立即生效，按设备分别保存。",
                        c,
                    )))
                    .child(picker),
            )
            .child(caption(format!("当前缩放：{current}%"), c))
    }
}
