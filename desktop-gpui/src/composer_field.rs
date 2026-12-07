use crate::workspace::Workspace;
use gpui_kit::component::{
    input::{InputEvent, Textarea, TextareaState},
    ActiveTheme, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::time::Duration;

const SHIMMER_PERIOD: Duration = Duration::from_millis(1800);
const WELCOME_HINT: &str = "今天帮你做些什么？@ 引用对话文件，/ 调用技能与指令";
const CHAT_HINT: &str = "发送消息...";
// Small 与 Medium 字号相同，较小的内部留白允许外围精确补足各缩放档的 12px/8px。
const NATIVE_INPUT_PADDING_X: f32 = 8.;
const NATIVE_INPUT_PADDING_Y: f32 = 2.;

struct ComposerField {
    native_hint: Option<&'static str>,
    input: Entity<TextareaState>,
    owner: WeakEntity<Workspace>,
    hint: &'static str,
    active: bool,
    welcome: bool,
}

impl Workspace {
    pub fn composer_field(
        &self,
        welcome: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.pending || self.streaming || self.busy;
        let hint = if self.pending {
            "正在准备会话..."
        } else if self.streaming {
            "原助理正在工作..."
        } else if self.busy {
            "正在提交消息..."
        } else if welcome {
            WELCOME_HINT
        } else {
            CHAT_HINT
        };
        let input = self.draft.clone();
        let owner = cx.weak_entity();
        let field = window.use_keyed_state("native-composer-field", cx, |window, cx| {
            let event_owner = owner.clone();
            cx.subscribe_in(
                &input,
                window,
                move |_, input, event: &InputEvent, w, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter {
                        secondary: false,
                        shift: false,
                    } => {
                        if input.update(cx, |field, cx| field.marked_text_range(w, cx).is_none()) {
                            let _ = event_owner.update(cx, |owner, cx| owner.send(w, cx));
                        }
                    }
                    _ => {}
                },
            )
            .detach();
            cx.observe_window_visibility(window, |_, _, _, cx| cx.notify())
                .detach();
            ComposerField {
                input,
                owner,
                hint,
                active,
                welcome,
                native_hint: None,
            }
        });
        let current = field.read(cx);
        if (current.hint, current.welcome, current.active) != (hint, welcome, active) {
            field.update(cx, |field, cx| {
                field.hint = hint;
                field.welcome = welcome;
                field.active = active;
                cx.notify();
            });
        }
        field.into_any_element()
    }
}

fn painted_hint(text: &'static str, phase: f32, muted: Hsla, foreground: Hsla) -> StyledText {
    let count = text.chars().count() as f32;
    let position = 1.2 * (1.0 - 2.0 * phase);
    let highlights = text.char_indices().enumerate().map(|(index, (start, ch))| {
        let location = ((index as f32 + 0.5) / count + 1.2 * position) / 2.2;
        let light = ((location - 0.2) / 0.3)
            .min((0.8 - location) / 0.3)
            .clamp(0.0, 1.0);
        let style = HighlightStyle {
            color: Some(muted.blend(foreground.opacity(light))),
            ..Default::default()
        };
        (start..start + ch.len_utf8(), style)
    });
    StyledText::new(text).with_highlights(highlights)
}

impl Render for ComposerField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = self.hint;
        let minimum = 3.375;
        let padding = if self.welcome {
            self.owner.upgrade().and_then(|s| s.read(cx).home.viewport)
                .map_or(16., |size| (f32::from(size.height) * 0.02).clamp(8., 16.))
        } else { f32::from(window.rem_size()) * 0.5 };
        let padding_x = if self.welcome { px(padding) } else { window.rem_size() * 0.75 };
        let padding_y = px(padding);
        let native_hint = if self.active { "" } else { hint };
        if self.native_hint != Some(native_hint) {
            self.input.update(cx, |input, cx| {
                input.set_placeholder(native_hint, window, cx)
            });
            self.native_hint = Some(native_hint);
        }
        let draft = self.input.clone();
        let variables = self
            .input
            .read(cx)
            .tokens()
            .iter()
            .any(|span| crate::scenario_content::Variable::from_token(span.token()).is_some());
        let owner = self.owner.clone();
        let drop_owner = owner.clone();
        let preview_owner = owner.clone();
        let focus = self.input.clone();
        let mut input = div()
            .key_context("NativeComposer")
            .on_action(cx.listener(|s, action: &crate::workspace_settings::shortcuts::Dispatch, w, cx| {
                if !matches!(action.id.as_str(), "send_message" | "newline_in_message") {
                    cx.propagate();
                    return;
                }
                let composing = s.input.update(cx, |input, cx| input.marked_text_range(w, cx).is_some());
                if composing { return; }
                if action.id == "send_message" {
                    let _ = s.owner.update(cx, |owner, cx| owner.send(w, cx));
                } else if action.id == "newline_in_message" {
                    s.input.update(cx, |input, cx| input.replace("\n", w, cx));
                }
            }))
            .relative()
            .flex_1()
            .w_full()
            .min_h(rems(minimum))
            .max_h(rems(12.375))
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                focus.update(cx, |input, cx| input.focus(w, cx));
            })
            .on_drop::<ExternalPaths>(move |files, w, cx| {
                let _ =
                    drop_owner.update(cx, |s, cx| s.attach_paths(files.paths().to_vec(), w, cx));
            })
            .child(
                Textarea::new(&self.input)
                    .with_size(gpui_kit::component::Size::Small)
                    .on_paste(move |item, w, cx| {
                        let files: Vec<_> = item
                            .entries()
                            .iter()
                            .filter_map(|entry| {
                                if let ClipboardEntry::ExternalPaths(paths) = entry {
                                    Some(paths.paths())
                                } else {
                                    None
                                }
                            })
                            .flatten()
                            .cloned()
                            .collect();
                        if files.is_empty() {
                            return false;
                        }
                        let _ = owner.update(cx, |s, cx| s.attach_paths(files, w, cx));
                        true
                    })
                    .token(move |token, w, cx| {
                        if let Some(file) = crate::attachment::Attachment::read(token.token()) {
                            return crate::attachment_badge::render(&file, token, &preview_owner, w, cx);
                        }
                        crate::scenario_variable::render(token, &draft, w, cx)
                    })
                    .when(variables, |field| field.line_height(rems(3.5)))
                    .aria_label(hint)
                    .appearance(false)
                    .bordered(false)
                    .min_h(rems(minimum))
                    .max_h(rems(12.375))
                    .items_start()
                    .px((padding_x - px(NATIVE_INPUT_PADDING_X)).max(px(0.)))
                    .py((padding_y - px(NATIVE_INPUT_PADDING_Y)).max(px(0.))),
            );
        if self.active && self.input.read(cx).text().len() == 0 {
            let muted = cx.theme().muted_foreground;
            let foreground = cx.theme().foreground;
            let label = div()
                .absolute()
                .top(padding_y.max(px(NATIVE_INPUT_PADDING_Y)))
                .left(padding_x.max(px(NATIVE_INPUT_PADDING_X)))
                .text_sm()
                .line_height(rems(1.25))
                .text_color(muted);
            let label = if window.is_visible() && !cx.reduce_motion() {
                label
                    .with_animation(
                        "placeholder-shimmer",
                        Animation::new(SHIMMER_PERIOD).repeat(),
                        move |label, phase| {
                            label.child(painted_hint(hint, phase, muted, foreground))
                        },
                    )
                    .into_any_element()
            } else {
                label.child(hint).into_any_element()
            };
            input = input.child(label);
        }
        input
    }
}
