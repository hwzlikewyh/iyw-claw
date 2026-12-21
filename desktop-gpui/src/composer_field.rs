use crate::workspace::Workspace;
use gpui_kit::component::{
    input::{InputEvent, Textarea, TextareaState},
    ActiveTheme, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::time::Duration;

const SHIMMER_PERIOD: Duration = Duration::from_millis(1800);
const WELCOME_HINT: &str = "今天帮你做些什么？@ 引用对话文件，# 引用技能，/ 调用指令";
#[path = "composer_skill_suggestions.rs"]
mod suggestions;
const CHAT_HINT: &str = "发送消息...";
// Small 与 Medium 字号相同，较小的内部留白允许外围精确补足各缩放档的 12px/8px。
const NATIVE_INPUT_PADDING_X: f32 = 8.;
const NATIVE_INPUT_PADDING_Y: f32 = 2.;

struct ComposerField {
    suggestions: suggestions::Suggestions,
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
        } else if welcome && self.controls.compact {
            "今天帮你做些什么？"
        } else if welcome {
            WELCOME_HINT
        } else {
            CHAT_HINT
        };
        let input = self.draft.clone();
        let owner = cx.weak_entity();
        let scope = crate::composer_source_menu::Scope::of(self);
        let api = self
            .api
            .clone()
            .filter(|_| self.home.account.profile.logged_in);
        let field = window.use_keyed_state("native-composer-field", cx, |window, cx| {
            let event_owner = owner.clone();
            cx.subscribe_in(
                &input,
                window,
                move |field: &mut ComposerField, input, event: &InputEvent, w, cx| match event {
                    InputEvent::Change | InputEvent::Focus => field.update_suggestions(w, cx),
                    InputEvent::Blur => {
                        field.suggestions.dismiss();
                        cx.notify();
                    }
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
                suggestions: suggestions::Suggestions::new(scope.clone(), None),
                input,
                owner,
                hint,
                active,
                welcome,
                native_hint: None,
            }
        });
        let current = field.read(cx);
        if (current.hint, current.welcome, current.active) != (hint, welcome, active)
            || current.suggestions.scope != scope
            || current.suggestions.api.is_some() != api.is_some()
        {
            field.update(cx, |field, cx| {
                if field.suggestions.scope != scope
                    || field.suggestions.api.is_some() != api.is_some()
                {
                    let same_inventory = field.suggestions.scope.agent == scope.agent
                        && field.suggestions.scope.path == scope.path
                        && field.suggestions.api.is_some() == api.is_some()
                        && !field.suggestions.loading
                        && !field.suggestions.file_loading();
                    if same_inventory {
                        field.suggestions.scope = scope;
                        field.suggestions.query = None;
                    } else {
                        field.suggestions = suggestions::Suggestions::new(scope, api);
                        field.fetch_skills(cx);
                    }
                }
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
    let position = 1.2 * (1.0 - 2.0 * phase);
    crate::motion::highlighted_text(text.into(), (muted, foreground), |offset| {
        let location = (offset + 1.2 * position) / 2.2;
        ((location - 0.2) / 0.3).min((0.8 - location) / 0.3)
    })
}

impl Render for ComposerField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = self.hint;
        let minimum = 3.375;
        let padding = if self.welcome {
            self.owner
                .upgrade()
                .and_then(|s| s.read(cx).home.viewport)
                .map_or(16., |size| (f32::from(size.height) * 0.02).clamp(8., 16.))
        } else {
            f32::from(window.rem_size()) * 0.5
        };
        let padding_x = if self.welcome {
            px(padding)
        } else {
            window.rem_size() * 0.75
        };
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
            .on_action(cx.listener(
                |s, action: &crate::workspace_settings::shortcuts::Dispatch, w, cx| {
                    if !matches!(action.id.as_str(), "send_message" | "newline_in_message") {
                        cx.propagate();
                        return;
                    }
                    let composing = s
                        .input
                        .update(cx, |input, cx| input.marked_text_range(w, cx).is_some());
                    if composing {
                        return;
                    }
                    if action.id == "send_message" {
                        let _ = s.owner.update(cx, |owner, cx| owner.send(w, cx));
                    } else if action.id == "newline_in_message" {
                        s.input.update(cx, |input, cx| input.replace("\n", w, cx));
                    }
                },
            ))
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
                        let mut files = Vec::new();
                        let mut clipboard_images = crate::attachment::ClipboardImages::default();
                        let mut clipboard_error = None;
                        for entry in item.entries() {
                            match entry {
                                ClipboardEntry::ExternalPaths(paths) => {
                                    files.extend(paths.paths().iter().cloned())
                                }
                                ClipboardEntry::Image(image) => {
                                    match clipboard_images.save(image) {
                                        Ok(path) => files.push(path),
                                        Err(error) => clipboard_error = Some(error),
                                    }
                                }
                                ClipboardEntry::String(_) => {}
                            }
                        }
                        if files.is_empty() {
                            if let Some(error) = clipboard_error {
                                let _ = owner.update(cx, |s, cx| {
                                    s.status = error;
                                    cx.notify();
                                });
                                return true;
                            }
                            return false;
                        }
                        let _ = owner
                            .update(cx, |s, cx| s.attach_files((files, clipboard_images), w, cx));
                        true
                    })
                    .token(move |token, w, cx| {
                        if let Some(file) = crate::attachment::Attachment::read(token.token()) {
                            return crate::attachment_badge::render(
                                &file,
                                token,
                                &preview_owner,
                                w,
                                cx,
                            );
                        }
                        crate::scenario_variable::render(token, &draft, w, cx)
                    })
                    .when(variables, |field| field.line_height(rems(3.5)))
                    .aria_label(if self.welcome && !self.active { WELCOME_HINT } else { hint })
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
            let label = if crate::control_motion::decorative_motion(window, cx) {
                label
                    .with_animation(
                        "placeholder-shimmer",
                        Animation::new(SHIMMER_PERIOD).repeat_synced().with_max_fps(crate::control_motion::text_rate(window, cx)),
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
        use gpui_kit::component::input::{
            Enter, Escape, IndentInline, MoveDown, MoveUp, OutdentInline,
        };
        input
            .capture_action(cx.listener(|s, _: &Escape, w, cx| s.skill_key("escape", w, cx)))
            .capture_action(cx.listener(|s, _: &MoveUp, w, cx| s.skill_key("up", w, cx)))
            .capture_action(cx.listener(|s, _: &MoveDown, w, cx| s.skill_key("down", w, cx)))
            .capture_action(cx.listener(|s, _: &IndentInline, w, cx| s.skill_key("tab", w, cx)))
            .capture_action(
                cx.listener(|s, _: &OutdentInline, w, cx| s.skill_key("shift-tab", w, cx)),
            )
            .capture_action(cx.listener(|s, action: &Enter, w, cx| {
                if !action.shift && !action.secondary {
                    s.skill_key("enter", w, cx)
                } else {
                    cx.propagate();
                }
            }))
            .capture_action(cx.listener(
                |s, action: &crate::workspace_settings::shortcuts::Dispatch, w, cx| {
                    if action.id == "send_message" {
                        s.skill_key("enter", w, cx)
                    } else {
                        cx.propagate();
                    }
                },
            ))
            .children(self.suggestion_menu(window, cx))
    }
}
