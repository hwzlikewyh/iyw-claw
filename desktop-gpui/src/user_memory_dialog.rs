use crate::{
    appearance::Colors, dialog_controls::text, native_dialog::NativeDialog, service::Service,
    workspace::Workspace,
};
use gpui_kit::{
    component::{
        input::{Textarea, TextareaState},
        notification::Notification,
        WindowExt,
    },
    *,
};
use serde_json::{json, Value};
use std::rc::Rc;

#[path = "user_memory_dialog_view.rs"]
mod view;
const DOCUMENTS: [(&str, &str); 3] = [("memory", "记忆"), ("profile", "档案"), ("soul", "人格")];

struct Correction {
    api: Service,
    modal: Option<WeakEntity<NativeDialog>>,
    settings: Value,
    document: &'static str,
    old: Entity<TextareaState>,
    new: Entity<TextareaState>,
    loading: bool,
    saving: bool,
    error: Option<String>,
}

impl Workspace {
    pub(crate) fn correct_user_memory(
        &mut self,
        content: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(api) = self.api.clone() else {
            return;
        };
        let form = cx.new(|cx| Correction::new((api, content), w, cx));
        let body = form.clone();
        let guard = form.downgrade();
        let modal = self.open_native_dialog(
            (
                crate::motion::DialogLayout::MemoryCorrection,
                "更正用户记忆",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|s| !s.read(cx).saving)),
            ),
            w,
            cx,
        );
        form.update(cx, |s, cx| {
            s.modal = Some(modal.downgrade());
            s.load(cx);
        });
    }
}

impl Correction {
    fn new((api, content): (Service, String), w: &mut Window, cx: &mut Context<Self>) -> Self {
        let old = cx.new(|cx| TextareaState::new(w, cx).placeholder("准确输入旧记忆内容"));
        let new = cx.new(|cx| TextareaState::new(w, cx));
        new.update(cx, |s, cx| s.set_value(content, w, cx));
        for input in [&old, &new] {
            cx.subscribe(input, |_: &mut Self, _, _: &gpui_kit::component::input::InputEvent, cx| cx.notify())
                .detach();
        }
        Self {
            api,
            old,
            new,
            modal: None,
            settings: Value::Null,
            document: "memory",
            loading: false,
            saving: false,
            error: None,
        }
    }

    fn writable(&self, document: &str) -> bool {
        let snapshot = &self.settings["documents"][document];
        snapshot["readable"] == true
            && snapshot["readonly"] == false
            && snapshot["etag"].is_string()
    }

    fn can_submit(&self, cx: &App) -> bool {
        let old = self.old.read(cx).value();
        let new = self.new.read(cx).value();
        !self.loading
            && !self.saving
            && self.writable(self.document)
            && !old.trim().is_empty()
            && !new.trim().is_empty()
            && old.trim() != new.trim()
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let api = self.api.clone();
        self.loading = true;
        self.error = None;
        cx.spawn(async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>("get_user_memory_settings", json!({})) })
                .await;
            let _ = owner.update(cx, |s, cx| {
                s.loading = false;
                match result {
                    Ok(settings) => {
                        s.settings = settings;
                        if !s.writable(s.document) {
                            s.document = DOCUMENTS
                                .iter()
                                .find(|(id, _)| s.writable(id))
                                .map_or("memory", |(id, _)| id);
                        }
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_submit(cx) {
            return;
        }
        let request = json!({"request":{
            "document":self.document, "oldContent":self.old.read(cx).value().as_ref(),
            "newContent":self.new.read(cx).value().as_ref(),
            "expectedEtag":self.settings["documents"][self.document]["etag"],
        }});
        let api = self.api.clone();
        self.saving = true;
        self.error = None;
        cx.spawn_in(w, async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { save(&api, request) })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                s.saving = false;
                match result {
                    Ok(()) => {
                        w.push_notification(Notification::success("用户记忆已更正"), cx);
                        s.close(w, cx);
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn close(&self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }
}

fn save(api: &Service, request: Value) -> Result<(), String> {
    let (status, body) = api.response_bytes("correct_user_memory", request)?;
    if (200..300).contains(&status) {
        return Ok(());
    }
    let error: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    // 只记录状态码，旧／新记忆内容不进入客户端日志。
    eprintln!("更正用户记忆失败：http_status={status}");
    if status == 409 || error["code"] == "conflict" {
        return Err("文档在打开期间发生变化，请重新加载后再试。".into());
    }
    Err(error["message"]
        .as_str()
        .unwrap_or("用户记忆更正失败，请稍后重试")
        .into())
}
