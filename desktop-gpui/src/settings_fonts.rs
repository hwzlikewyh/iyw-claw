use super::appearance_page::{description, section, title};
use super::*;
use crate::display_preferences::{Display, FontChoice, FAMILIES, SIZES};
use gpui_kit::{
    assets::IconName,
    component::{
        button::Button,
        menu::{DropdownMenu, PopupMenuItem},
        switch::Switch,
        Disableable,
    },
};

#[derive(Clone, Copy)]
enum Area {
    Interface,
    Editor,
    Terminal,
}
impl Area {
    fn label(self) -> &'static str {
        match self {
            Self::Interface => "界面",
            Self::Editor => "编辑器",
            Self::Terminal => "终端",
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Interface => 0,
            Self::Editor => 1,
            Self::Terminal => 2,
        }
    }
    fn get(self, d: &Display) -> &FontChoice {
        match self {
            Self::Interface => &d.ui,
            Self::Editor => &d.editor,
            Self::Terminal => &d.terminal,
        }
    }
    fn edit(self, d: &mut Display) -> &mut FontChoice {
        match self {
            Self::Interface => &mut d.ui,
            Self::Editor => &mut d.editor,
            Self::Terminal => &mut d.terminal,
        }
    }
}

impl Settings {
    pub(super) fn font_inputs(w: &mut Window, cx: &mut Context<Self>) -> [Entity<InputState>; 3] {
        [Area::Interface, Area::Editor, Area::Terminal].map(|area| {
            let display = Display::current(cx);
            let initial = area.get(&display).custom.clone();
            let input = cx.new(|cx| InputState::new(w, cx).placeholder("输入系统字体名称"));
            input.update(cx, |s, cx| s.set_value(initial, w, cx));
            cx.subscribe_in(&input, w, move |s, input, event, w, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let custom = input
                    .read(cx)
                    .value()
                    .chars()
                    .filter(|ch| !ch.is_control() && !"\\\"';{}<>".contains(*ch))
                    .take(64)
                    .collect::<String>();
                s.change_display(|d| area.edit(d).custom = custom, w, cx);
            })
            .detach();
            input
        })
    }
    pub(super) fn font_appearance(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let d = Display::current(cx);
        let mut body = v_flex().p_4().gap_4();
        for area in [Area::Interface, Area::Editor, Area::Terminal] {
            body = body.child(self.font_row(area, &d, cx));
        }
        let preview = v_flex()
            .gap_2()
            .p_3()
            .rounded(px(10.))
            .border_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.3))
            .child(
                div()
                    .font_family(d.ui.family().to_owned())
                    .text_sm()
                    .child("The quick brown fox jumps over the lazy dog — 0123456789"),
            )
            .child(
                div()
                    .font_family(d.editor.family().to_owned())
                    .text_size(rems(f32::from(d.editor.size) / 16.))
                    .child("const sum = (a, b) => a + b   // 0 != 1, x >= y"),
            )
            .child(
                div()
                    .font_family(d.terminal.family().to_owned())
                    .text_size(rems(f32::from(d.terminal.size) / 16.))
                    .text_color(c.muted_fg)
                    .child("$ git commit -m \"feat: done\""),
            );
        section("字体","为界面、代码编辑器和终端分别选择字体。内置字体按需加载；选择“自定义…”可使用系统已安装的任意字体。",IconName::Type,body.child(title("实时预览")).child(preview),c)
    }
    fn font_row(&self, area: Area, d: &Display, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let font = area.get(d);
        let mono = !matches!(area, Area::Interface);
        let owner = cx.weak_entity();
        let selected = font.id.clone();
        let trigger = Button::new(("font-family", area.index()))
            .outline()
            .w(rems(18.))
            .max_w_full()
            .h_9()
            .accessibility_label(format!("{}字体", area.label()))
            .label(font.label().to_string())
            .dropdown_menu(move |mut menu, _, _| {
                for (id, name) in FAMILIES.into_iter().chain([("custom", "自定义…")]) {
                    if mono && matches!(id, "system-ui" | "inter" | "geist") {
                        continue;
                    }
                    let owner = owner.clone();
                    menu = menu.item(PopupMenuItem::new(name).checked(selected == id).on_click(
                        move |_, w, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                s.change_display(|d| area.edit(d).id = id.into(), w, cx)
                            });
                        },
                    ));
                }
                menu
            });
        let mut row = h_flex().gap_2().flex_wrap().child(trigger);
        if mono {
            row = row.child(self.font_size(area, font.size, cx));
        }
        let mut body = v_flex().gap_2().child(title(area.label())).child(row);
        if font.id == "custom" {
            body = body.child(
                Input::new(&self.font_inputs[area.index()])
                    .aria_label(format!("{}自定义字体", area.label()))
                    .w(rems(18.)),
            );
        }
        if mono {
            let possible = font.supports_ligatures();
            body = body.child(
                h_flex()
                    .gap_2()
                    .child(
                        Switch::new(("ligatures", area.index()))
                            .accessibility_label(format!("{}编程连字", area.label()))
                            .checked(possible && font.ligatures)
                            .disabled(!possible)
                            .on_click(cx.listener(move |s, on, w, cx| {
                                s.change_display(|d| area.edit(d).ligatures = *on, w, cx)
                            })),
                    )
                    .child(description(
                        if possible {
                            "启用编程连字"
                        } else {
                            "当前字体不支持连字"
                        },
                        c,
                    )),
            );
        }
        if matches!(area, Area::Editor) {
            body = body.child(
                h_flex()
                    .gap_2()
                    .child(
                        Switch::new("editor-wrap")
                            .accessibility_label("自动换行")
                            .checked(d.wrap)
                            .on_click(cx.listener(|s, on, w, cx| {
                                s.change_display(|d| d.wrap = *on, w, cx)
                            })),
                    )
                    .child(description("自动换行", c)),
            );
        }
        body
    }
    fn font_size(&self, area: Area, current: u8, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        Button::new(("font-size", area.index()))
            .outline()
            .label(format!("{current} px"))
            .accessibility_label(format!("{}字号", area.label()))
            .dropdown_menu(move |mut menu, _, _| {
                for size in SIZES {
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(format!("{size} px"))
                            .checked(size == current)
                            .on_click(move |_, w, cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    s.change_display(|d| area.edit(d).size = size, w, cx)
                                });
                            }),
                    );
                }
                menu
            })
    }
}
