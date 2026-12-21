use crate::{appearance::Colors, dialog_controls::text, workspace::Workspace};
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex},
    prelude::FluentBuilder,
    *,
};
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Permission,
    Question,
    Channel,
}
impl Kind {
    fn field(self) -> &'static str {
        match self {
            Self::Permission => "request_id",
            Self::Question => "question_id",
            Self::Channel => "confirmation_id",
        }
    }
}
#[derive(Default)]
pub(crate) struct Pending {
    pub value: Option<Value>,
    pub sending: Option<String>,
    pub failed: bool,
    answered: Option<String>,
}
impl Pending {
    pub fn id(&self, k: Kind) -> Option<&str> {
        self.value.as_ref()?.get(k.field())?.as_str()
    }
    fn sync(&mut self, k: Kind, value: &Value) {
        let id = value[k.field()].as_str();
        if id.is_some() && id == self.answered.as_deref() {
            return;
        }
        if self.id(k) != id {
            self.sending = None;
            self.failed = false;
        }
        self.answered = None;
        if self.value.as_ref() != Some(value) {
            self.value = value.is_object().then(|| value.clone());
        }
    }
}
#[derive(Default)]
pub(crate) struct Cards {
    pub(crate) target:Option<crate::bot_groups::pending::Target>,
    pub permission: Pending,
    pub channel: Pending,
    pub question: Pending,
}
impl Cards {
    pub fn sync(&mut self, snapshot: &Value) {
        self.permission
            .sync(Kind::Permission, &snapshot["pending_permission"]);
        self.channel
            .sync(Kind::Channel, &snapshot["pending_channel_confirmation"]);
        self.question
            .sync(Kind::Question, &snapshot["pending_question"]);
    }
    pub fn waiting(&self) -> bool {
        self.permission.value.is_some()
            || self.question.value.is_some()
            || self.channel.value.is_some()
    }
    fn get_mut(&mut self, k: Kind) -> &mut Pending {
        match k {
            Kind::Permission => &mut self.permission,
            Kind::Channel => &mut self.channel,
            Kind::Question => &mut self.question,
        }
    }
}
pub(crate) enum Reply {
    Permission(String),
    Channel(bool),
    Question(Value),
}
impl Workspace {
    pub(crate) fn send_reply(&mut self, (target,id):(Option<crate::bot_groups::pending::Target>,&str), reply: Reply, cx: &mut Context<Self>) {
        let Some(conn) = target.as_ref().map(|t|t.connection.clone()).or_else(||self.connection.clone()) else {
            return;
        };
        let (kind, command, args, choice) = match reply {
            Reply::Permission(option) => (
                Kind::Permission,
                "acp_respond_permission",
                json!({"connectionId":conn,"requestId":id,"optionId":option}),
                option,
            ),
            Reply::Channel(confirmed) => (
                Kind::Channel,
                "acp_respond_channel_confirmation",
                json!({"connectionId":conn,"confirmationId":id,"confirmed":confirmed}),
                confirmed.to_string(),
            ),
            Reply::Question(answer) => (
                Kind::Question,
                "acp_answer_question",
                json!({"connectionId":conn,"questionId":id,"answer":answer}),
                "answer".into(),
            ),
        };
        let Some(cards)=self.cards_for(target.as_ref()) else{return};
        let state = cards.get_mut(kind);
        if state.id(kind) != Some(id) || state.sending.is_some() {
            return;
        }
        state.sending = Some(choice);
        state.failed = false;
        let id = id.to_owned();
        let verify=target.clone();
        let expected=state.value.clone();
        self.run(
            cx,
            move |api| {
                if let Some(step)=verify{
                    step.verify(&api,kind,expected.as_ref())?;
                }
                api.call::<Value>(command,args)
            },
            move |s, res, cx| {
                if target.is_none() && s.connection.as_deref() != Some(&conn) {
                    return;
                }
                let Some(cards)=s.cards_for(target.as_ref()) else{return};
                let state = cards.get_mut(kind);
                if state.id(kind) != Some(&id) {
                    return;
                }
                state.sending = None;
                match res {
                    Ok(_) => {
                        state.answered = Some(id);
                        state.value = None;
                    }
                    Err(_) => {
                        state.failed = true;
                        eprintln!("聊天确认未送达：{command}");
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }
    pub(super) fn pending_rows(&self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.pending_for(&self.cards,w,cx)
    }
    fn cards_for(&mut self,target:Option<&crate::bot_groups::pending::Target>)->Option<&mut Cards>{
        match target{Some(t)=>self.bots.cards.get_mut(t),None=>Some(&mut self.cards)}
    }
    pub(crate) fn pending_for(&self,cards:&Cards,w:&mut Window,cx:&mut Context<Self>)->AnyElement{
        if !cards.waiting() {
            return div().into_any_element();
        }
        let mut rows = v_flex().min_w_0();
        if let Some(v) = &cards.permission.value {
            rows = rows.child(
                h_flex().w_full().justify_center().child(
                    div().w_full().max_w(rems(56.)).px_4()
                        .child(self.permission_card((v,cards), w, cx)),
                ),
            );
        }
        if let Some(v) = &cards.channel.value {
            rows = rows.child(self.channel_card((v,cards), cx));
        }
        if let Some(v) = &cards.question.value {
            rows = rows.child(self.question_card((v,cards), w, cx));
        }
        let height = f32::from(w.viewport_size().height);
        let limit = if cards.question.value.is_some() {
            (height * 0.7).min(height - 272.)
        } else {
            height * 0.5
        };
        div()
            .id("pending-cards")
            .max_h(px(limit.max(110.)))
            .min_h_0()
            .flex_shrink_0()
            .overflow_y_scroll()
            .child(rows)
            .into_any_element()
    }
}
pub(super) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    c: Colors,
) -> Button {
    let label = label.into();
    Button::new(id)
        .accessibility_label(label.clone())
        .flex()
        .items_center()
        .justify_center()
        .min_h(px(32.))
        .px(px(12.))
        .py(px(6.))
        .gap(px(6.))
        .rounded(px(8.))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(c.foreground)
        .hover(move |b| b.bg(c.muted))
        .styles(|s| s.disabled(|b| b.opacity(0.5)))
        .child(text(label))
}
pub(super) fn glyph(name: &str, size: f32) -> gpui_kit::component::Icon {
    let bytes: &'static [u8] = match name {
        "key" => include_bytes!("../assets/chat/KeyRound.svg"),
        "trash" => include_bytes!("../assets/dialog/Trash2.svg"),
        "shield" => include_bytes!("../assets/chat/ShieldAlert.svg"),
        "allow" => include_bytes!("../assets/account/ShieldCheck.svg"),
        "x" => include_bytes!("../assets/dialog/X.svg"),
        "question" => include_bytes!("../assets/chat/MessageCircleQuestionMark.svg"),
        "folder" => include_bytes!("../assets/dialog/FolderOpen.svg"),
        _ => include_bytes!("../assets/account/Check.svg"),
    };
    crate::sidebar_controls::icon(bytes, size)
}
#[path = "channel_confirmation.rs"]
mod channel;
#[path = "chat_permission.rs"]
mod permission;
#[path = "chat_question.rs"]
mod question;
