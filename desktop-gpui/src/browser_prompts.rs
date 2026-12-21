use super::*;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    v_flex, ActiveTheme, Disableable, Sizable,
};
use gpui_kit::prelude::FluentBuilder;

#[derive(Clone, Deserialize)]
pub(super) struct Request {
    id: String,
    tab: String,
    kind: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    initial: String,
}

pub(super) struct Dialog {
    request: Request,
    input: Entity<InputState>,
    commands: async_channel::Sender<Value>,
    busy: bool,
    error: Option<String>,
    focus: FocusHandle,
}

impl Browser {
    pub(super) fn sync_prompts(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(request) = self.state.prompt.clone().filter(|_| self.visible) else {
            self.prompt = None;
            self.choosing = None;
            return;
        };
        if matches!(request.kind.as_str(), "select_single" | "select_multiple") {
            self.prompt = None;
            if self.choosing.as_ref() != Some(&request.id) {
                self.choose_files(request, cx);
            }
            return;
        }
        if let Some(dialog) = self
            .prompt
            .as_ref()
            .filter(|p| p.read(cx).request.id == request.id)
        {
            if let Some(reason) = self.error.take() {
                dialog.update(cx, |d, cx| {
                    d.busy = false;
                    d.error = Some(match reason.as_str() {
                        "The browser rejected an event command" => {
                            "网页未接受响应，请重试。".into()
                        }
                        _ => reason,
                    });
                    cx.notify();
                });
            }
            return;
        }
        let commands = self.commands.clone();
        self.prompt = Some(cx.new(|cx| Dialog::new(request, commands, (w, cx))));
    }

    fn choose_files(&mut self, request: Request, cx: &mut Context<Self>) {
        self.choosing = Some(request.id.clone());
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: request.kind == "select_multiple",
            prompt: Some("选择要上传的文件".into()),
        });
        cx.spawn(async move |owner, cx| {
            let paths = match picker.await {
                Ok(Ok(Some(paths))) => paths,
                _ => vec![],
            };
            let _ = owner.update(cx, |s, _| {
                if s.choosing.as_ref() == Some(&request.id) {
                    s.send(
                        json!({"action":"choose","tab":request.tab,"id":request.id,"files":paths}),
                    );
                }
            });
        })
        .detach();
    }
}

impl Dialog {
    fn new(
        request: Request,
        commands: async_channel::Sender<Value>,
        (w, cx): (&mut Window, &mut Context<Self>),
    ) -> Self {
        let input = cx.new(|cx| InputState::new(w, cx));
        let focus = cx.focus_handle();
        if request.kind == "prompt" {
            input.update(cx, |field, cx| {
                field.set_value(request.initial.clone(), w, cx);
                field.focus(w, cx);
            });
        } else {
            focus.focus(w, cx);
        }
        Self {
            request,
            input,
            commands,
            busy: false,
            error: None,
            focus,
        }
    }

    fn answer(&mut self, accept: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.error = None;
        let text = if self.request.kind == "prompt" {
            self.input.read(cx).value().to_string()
        } else {
            String::new()
        };
        let command = json!({"action":"dialog","tab":self.request.tab,"id":self.request.id,"accept":accept,"text":text});
        self.busy = self.commands.try_send(command).is_ok();
        if !self.busy {
            self.error = Some("浏览器连接已断开，请重新打开浏览器。".into());
        }
        cx.notify();
    }

    fn actions(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .justify_end()
            .gap_2()
            .when(self.request.kind != "alert", |v| {
                v.child(
                    Button::new("browser-decline")
                        .outline()
                        .small()
                        .rounded_full()
                        .label("取消")
                        .disabled(self.busy)
                        .on_click(cx.listener(|s, _, _, cx| s.answer(false, cx))),
                )
            })
            .child(
                Button::new("browser-accept")
                    .primary()
                    .small()
                    .rounded_full()
                    .label("确定")
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, _, cx| s.answer(true, cx))),
            )
    }
}

impl Dialog {
    fn handle_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        if !matches!(key, "enter" | "escape") {
            return;
        }
        if self
            .input
            .update(cx, |f, cx| f.marked_text_range(w, cx).is_some())
        {
            return;
        }
        w.prevent_default();
        cx.stop_propagation();
        self.answer(key == "enter", cx);
    }
}
impl Render for Dialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match self.request.kind.as_str() {
            "confirm" => "网页确认",
            "before_unload" => "离开网页",
            "prompt" => "网页输入",
            _ => "网页提示",
        };
        v_flex()
            .size_full()
            .p_4()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.35))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::handle_key))
            .child(
                v_flex()
                    .w_full()
                    .max_w(rems(28.))
                    .max_h_full()
                    .p_5()
                    .gap_3()
                    .bg(cx.theme().popover)
                    .rounded_xl()
                    .shadow_lg()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .id("browser-prompt-message")
                            .overflow_y_scroll()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.request.message.clone()),
                    )
                    .when(self.request.kind == "prompt", |v| {
                        v.child(Input::new(&self.input).aria_label("网页输入"))
                    })
                    .when_some(self.error.clone(), |v, error| {
                        v.child(div().text_xs().text_color(cx.theme().danger).child(error))
                    })
                    .child(self.actions(cx)),
            )
    }
}
