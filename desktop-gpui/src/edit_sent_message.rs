use super::{EditTarget, Workspace, BUSY, CHANGED, UNAVAILABLE};
use crate::{
    appearance::Colors,
    motion::DialogLayout,
    native_dialog::NativeDialog,
    selector_data::Selection,
    service::{Conversation, Project, Service},
};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        input::{InputEvent, Textarea, TextareaState},
        v_flex, Disableable,
    },
    prelude::FluentBuilder,
    *,
};
use serde_json::{json, Value};
use std::rc::Rc;

const TITLE: &str = "编辑重发";
const HINT: &str =
    "发送后，当前对话会从修改后的消息重新回答。此消息之后的旧内容将从当前对话中移除。";

struct Editor {
    owner: WeakEntity<Workspace>,
    modal: Option<WeakEntity<NativeDialog>>,
    target: EditTarget,
    original: String,
    input: Entity<TextareaState>,
    epoch: u64,
    saving: bool,
    error: Option<String>,
}

struct Request {
    chat: Conversation,
    folder: Project,
    selection: Selection,
    binding: Option<String>,
    target: EditTarget,
    original: String,
    text: String,
}

impl Request {
    fn send(mut self, api: Service) -> Result<(String, Value), String> {
        api.require_account()?;
        self.chat.external_id = Some(self.target.session.clone());
        if self.chat.agent_type == "claude_code" && self.target.message.is_none() {
            self.target.resolve(&api, self.chat.id, &self.original)?;
        }
        let binding = match self.binding {
            Some(id) => id,
            None => api.connect((&self.folder, &self.chat, false), &self.selection)?,
        };
        if !api.owns_connection(self.chat.id, &binding) {
            return Err("该会话由另一个窗口控制，请在原窗口编辑。".into());
        }
        let snapshot: Value =
            api.call("acp_get_session_snapshot", json!({"connectionId":binding}))?;
        if snapshot["status"] != "connected" || Workspace::has_queued_input(&snapshot) {
            return Err(BUSY.into());
        }
        if snapshot["fork_supported"] != true {
            return Err(UNAVAILABLE.into());
        }
        let args = json!({
            "connectionId": binding,
            "conversationId": self.chat.id,
            "folderId": self.chat.folder_id,
            "target": self.target.payload(&self.original, &self.text)
        });
        api.call("acp_fork", args).map(|result| (binding, result))
    }
}

impl Workspace {
    pub(crate) fn edit_sent_message(
        &mut self,
        (target, original): (EditTarget, String),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(reason) = self.edit_blocked(&target) {
            self.status = reason.into();
            cx.notify();
            return;
        }
        let owner = cx.weak_entity();
        let input = cx.new(|cx| TextareaState::new(w, cx));
        input.update(cx, |field, cx| field.set_value(original.clone(), w, cx));
        let form = cx.new(|cx| {
            cx.subscribe(&input, |_: &mut Editor, _, _: &InputEvent, cx| cx.notify())
                .detach();
            Editor {
                owner,
                modal: None,
                target,
                original,
                input: input.clone(),
                epoch: self.epoch,
                saving: false,
                error: None,
            }
        });
        let body = form.clone();
        let guard = form.downgrade();
        let dialog = self.open_native_dialog(
            (
                DialogLayout::Standard,
                TITLE,
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|form| !form.read(cx).saving)),
            ),
            w,
            cx,
        );
        form.update(cx, |form, _| form.modal = Some(dialog.downgrade()));
        input.update(cx, |field, cx| field.focus(w, cx));
    }
}

impl Editor {
    fn request(&self, text: String, cx: &mut Context<Self>) -> Result<Request, String> {
        self.owner
            .update(cx, |s, cx| {
                if s.epoch != self.epoch || !s.history.matches_edit(&self.target, &self.original) {
                    return Err(CHANGED.into());
                }
                if let Some(reason) = s.edit_blocked(&self.target) {
                    return Err(reason.to_owned());
                }
                let request = Request {
                    chat: s.selected.clone().ok_or(CHANGED)?,
                    folder: s.project.clone().ok_or(CHANGED)?,
                    selection: s.connect_selection(cx),
                    binding: s.connection.clone(),
                    target: self.target.clone(),
                    original: self.original.clone(),
                    text,
                };
                s.fork_pending = true;
                cx.notify();
                Ok(request)
            })
            .map_err(|_| CHANGED.to_owned())?
    }

    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        if self.saving || (text.trim().is_empty() && self.target.images == 0) {
            return;
        }
        let Some(api) = self.owner.upgrade().and_then(|s| s.read(cx).api.clone()) else {
            return;
        };
        let request = match self.request(text.clone(), cx) {
            Ok(request) => request,
            Err(reason) => {
                self.error = Some(reason);
                cx.notify();
                return;
            }
        };
        self.saving = true;
        self.error = None;
        cx.notify();
        let id = request.chat.id;
        let epoch = self.epoch;
        let workspace = self.owner.clone();
        cx.spawn_in(w, async move |form, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { request.send(api) })
                .await;
            let done = workspace.update(cx, |s, cx| s.finish_edit((epoch, id, &text), result, cx));
            let _ = form.update_in(cx, |form, w, cx| {
                form.saving = false;
                match done {
                    Ok(Ok(())) => form.close(w, cx),
                    Ok(Err(message)) => form.error = Some(message),
                    Err(_) => form.error = Some(CHANGED.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        let empty = self.target.images == 0 && self.input.read(cx).value().trim().is_empty();
        h_flex()
            .gap_2()
            .justify_end()
            .child(
                Button::new("cancel-edit-message")
                    .ghost()
                    .label("取消")
                    .disabled(self.saving)
                    .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
            )
            .child(
                Button::new("resend-edit-message")
                    .primary()
                    .label(TITLE)
                    .loading(self.saving)
                    .disabled(self.saving || empty)
                    .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
            )
    }

    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }
}
impl Workspace {
    fn finish_edit(
        &mut self,
        (epoch, id, text): (u64, i32, &str),
        result: Result<(String, Value), String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.refresh_sidebar(cx);
        if self.epoch != epoch || !self.active(id) {
            return Err(CHANGED.into());
        }
        self.fork_pending = false;
        cx.notify();
        let (binding, mut reply) = result?;
        if self
            .connection
            .as_ref()
            .is_some_and(|current| current != &binding)
        {
            return Err(CHANGED.into());
        }
        self.apply_fork(&reply, (id, binding), cx)?;
        if reply["editSendError"].is_string() {
            self.edit_failed(&mut reply, text, cx);
        } else {
            self.streaming = true;
        }
        Ok(())
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::get(cx);
        v_flex()
            .relative()
            .p_6()
            .gap_6()
            .text_sm()
            .text_color(colors.foreground)
            .child(
                div()
                    .pr_10()
                    .text_lg()
                    .font_weight(FontWeight::MEDIUM)
                    .child(TITLE),
            )
            .child(
                Button::new("close-edit-message")
                    .ghost()
                    .absolute()
                    .right_4()
                    .top_4()
                    .size_8()
                    .icon(IconName::X)
                    .accessibility_label("关闭")
                    .disabled(self.saving)
                    .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
            )
            .child(
                Textarea::new(&self.input)
                    .aria_label(TITLE)
                    .disabled(self.saving)
                    .h(rems(6.))
                    .rounded_md(),
            )
            .child(div().text_xs().text_color(colors.muted_fg).child(HINT))
            .when_some(self.error.clone(), |body, message| {
                body.child(
                    div()
                        .id("edit-send-error")
                        .role(Role::Alert)
                        .text_xs()
                        .text_color(colors.danger())
                        .child(message),
                )
            })
            .child(self.footer(cx))
    }
}
