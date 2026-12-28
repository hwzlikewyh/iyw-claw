use super::*;
use gpui_kit::component::{ActiveTheme, Disableable};

const HINTS: [&str; 12] = [
    "打开或关闭会话搜索面板",
    "显示或隐藏会话列表侧边栏",
    "显示或隐藏辅助信息面板",
    "在当前文件夹中创建新的对话标签",
    "选择或新建文件夹，并将其设为当前项目",
    "打开设置窗口",
    "关闭当前会话或文件标签",
    "当文件面板处于活动状态时关闭所有打开的文件标签",
    "切换到下一个会话或文件标签页",
    "切换到上一个会话或文件标签页",
    "在输入框中发送当前消息",
    "在输入框中插入换行符",
];
const RECORD_INSTRUCTION: &str =
    "点击右侧按钮后按下组合键即可修改。建议使用 Ctrl/Cmd、Alt、Shift 的组合。按 Esc 可取消录制。";

impl Shortcuts {
    fn reset_button(&self, prefs: &Preferences, cx: &Context<Self>) -> Button {
        let is_default = KEYS.iter().all(|(id, _, default)| {
            prefs
                .shortcuts
                .get(*id)
                .map(String::as_str)
                .unwrap_or(default)
                == *default
        });
        Button::new("reset-shortcuts")
            .outline()
            .h_8()
            .px_3()
            .text_sm()
            .line_height(rems(1.25))
            .rounded(px(26.))
            .icon(IconName::RotateCcw)
            .label("恢复默认")
            .disabled(is_default)
            .on_click(cx.listener(|s, _, _, cx| {
                let mut prefs = Preferences::current(cx);
                prefs.shortcuts.clear();
                match prefs.save(cx) {
                    Ok(()) => {
                        install(cx);
                        s.error = None;
                    }
                    Err(error) => s.error = Some(error),
                }
                s.recording = None;
                cx.notify();
            }))
    }
    fn shortcut_row(&self, index: usize, prefs: &Preferences, cx: &Context<Self>) -> Div {
        let (id, label, default) = KEYS[index];
        let recording = self.recording == Some(id);
        let current = prefs
            .shortcuts
            .get(id)
            .map(String::as_str)
            .unwrap_or(default);
        let display = if recording {
            "按下快捷键...".into()
        } else {
            display_key(current)
        };
        let control = Button::new(id)
            .h_8()
            .px_3()
            .min_w(rems(9.))
            .text_sm()
            .line_height(rems(1.25))
            .font_family(cx.theme().mono_font_family.clone())
            .rounded(px(26.))
            .when(recording, |b| b.primary())
            .when(!recording, |b| b.secondary())
            .label(display)
            .accessibility_label(format!("修改{label}快捷键"))
            .on_click(cx.listener(move |s, _, w, cx| {
                s.recording = if s.recording == Some(id) {
                    None
                } else {
                    Some(id)
                };
                s.focus.focus(w, cx);
                cx.notify();
            }));
        let c = crate::appearance::Colors::get(cx);
        h_flex()
            .w_full()
            .gap_4()
            .px_4()
            .py_3()
            .justify_between()
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label),
                    )
                    .child(
                        div()
                            .text_xs()
                            .line_height(rems(1.))
                            .truncate()
                            .text_color(c.muted_fg)
                            .child(HINTS[index]),
                    ),
            )
            .child(div().flex_shrink_0().child(control))
            .when(index > 0, |v| {
                v.border_t_1()
                    .border_color(crate::appearance::Colors::get(cx).border.opacity(0.6))
            })
    }
}
impl Render for Shortcuts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prefs = Preferences::current(cx);
        let c = crate::appearance::Colors::get(cx);
        let rows = v_flex()
            .rounded(rems(0.875))
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .overflow_hidden()
            .children((0..KEYS.len()).map(|i| self.shortcut_row(i, &prefs, cx)));
        let body = v_flex()
            .gap_3()
            .child(rows)
            .children(self.error.as_ref().map(|e| form::status(e, true, cx)));
        div()
            .size_full()
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::record))
            .child(form::page_with_action(
                "native-settings-shortcuts",
                ("快捷键", RECORD_INSTRUCTION, IconName::Keyboard),
                Some(self.reset_button(&prefs, cx).into_any_element()),
                body,
                cx,
            ))
    }
}
pub(super) fn display_key(value: &str) -> String {
    value
        .split('+')
        .map(|key| match key {
            "mod" => {
                if cfg!(target_os = "macos") {
                    "⌘".into()
                } else {
                    "Ctrl".into()
                }
            }
            "ctrl" => "Ctrl".into(),
            "alt" => "Alt".into(),
            "shift" => "Shift".into(),
            "enter" => "Enter".into(),
            "tab" => "Tab".into(),
            "space" => "Space".into(),
            "escape" => "Esc".into(),
            "backspace" => "Backspace".into(),
            "delete" => "Delete".into(),
            "up" | "arrowup" => "Up".into(),
            "down" | "arrowdown" => "Down".into(),
            "left" | "arrowleft" => "Left".into(),
            "right" | "arrowright" => "Right".into(),
            other => other.to_uppercase(),
        })
        .collect::<Vec<String>>()
        .join(if cfg!(target_os = "macos") { "" } else { "+" })
}
