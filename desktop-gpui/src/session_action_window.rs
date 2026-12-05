use crate::{
    appearance::Colors, dialog_controls::text, native_dialog::NativeDialog, service::Service,
    workspace::Workspace,
};
use gpui_kit::{
    component::{
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use serde_json::{json, Value};
use std::rc::Rc;
#[path = "session_action_data.rs"]
mod data;
#[path = "session_action_view.rs"]
mod view;
struct SessionAction {
    api: Service,
    owner: WeakEntity<Workspace>,
    modal: Option<WeakEntity<NativeDialog>>,
    id: i32,
    op: &'static str,
    input: Entity<InputState>,
    detail: Option<Value>,
    error: Option<String>,
    busy: bool,
    loading: Option<Task<()>>,
    page: usize,
}
impl Workspace {
    pub(crate) fn native_session_action(
        &mut self,
        id: i32,
        op: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if op == "automation" {
            self.automation_from_conversation(id, w, cx);
            return;
        }
        let Some(api) = self.api.clone() else {
            return;
        };
        let owner = cx.weak_entity();
        let input = cx.new(|cx| {
            InputState::new(w, cx).placeholder(if op == "search" {
                "搜索消息…"
            } else {
                "会话标题"
            })
        });
        let form = cx.new(|cx| SessionAction::new((api, owner, id, op, input), cx));
        let body = form.clone();
        let guard = form.downgrade();
        let modal = self.open_native_dialog(
            (
                crate::motion::DialogLayout::Standard,
                title(op),
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|s| !s.read(cx).busy)),
            ),
            w,
            cx,
        );
        form.update(cx, |s, cx| {
            s.modal = Some(modal.downgrade());
            s.load(w, cx);
        });
    }
}
fn title(op: &str) -> &'static str {
    match op {
        "rename" => "重命名会话",
        "delete" => "删除会话",
        "details" => "会话详情",
        "search" => "查找消息",
        "copy-content" => "复制会话内容",
        _ => "导出会话",
    }
}
impl SessionAction {
    fn new(
        (api, owner, id, op, input): (
            Service,
            WeakEntity<Workspace>,
            i32,
            &'static str,
            Entity<InputState>,
        ),
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&input, |s: &mut SessionAction, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                s.page = 0;
                cx.notify();
            }
        })
        .detach();
        SessionAction {
            api,
            owner,
            modal: None,
            id,
            op,
            input,
            detail: None,
            error: None,
            busy: false,
            loading: None,
            page: 0,
        }
    }

    fn close(&self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(m) = &self.modal {
            NativeDialog::dismiss(m, w, cx);
        }
    }
    fn load(&mut self, w: &Window, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let id = self.id;
        let all = matches!(self.op, "search" | "copy-content" | "markdown" | "html");
        self.error = None;
        self.loading = Some(cx.spawn_in(w, async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { data::load(&api, id, all) })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                s.loading = None;
                match result {
                    Ok(detail) => {
                        if s.op == "rename" {
                            s.input.update(cx, |i, cx| {
                                i.set_value(
                                    detail["summary"]["title"].as_str().unwrap_or(""),
                                    w,
                                    cx,
                                )
                            });
                        }
                        s.detail = Some(detail);
                    }
                    Err(e) => {
                        eprintln!("读取会话 {id} 操作内容失败：{e}");
                        s.error = Some(e);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn finish_submit(
        &mut self,
        result: Result<Value, String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        match result {
            Ok(_) => {
                let _ = self.owner.update(cx, |o, cx| {
                    if self.op == "delete" {
                        o.remove_managed_conversation(self.id, w, cx);
                    }
                    o.refresh_sidebar(cx);
                });
                self.close(w, cx);
            }
            Err(e) => {
                eprintln!("会话操作 {} 失败：{e}", self.op);
                self.error = Some(e);
            }
        }
        cx.notify();
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.detail.is_none() {
            return;
        }
        if matches!(self.op, "markdown" | "html" | "copy-content") {
            self.export(w, cx);
            return;
        }
        let name = self.input.read(cx).value().trim().to_owned();
        if self.op == "rename" && name.is_empty() {
            self.error = Some("请输入会话标题".into());
            cx.notify();
            return;
        }
        let (cmd, args) = match self.op {
            "rename" => (
                "update_conversation_title",
                json!({"conversationId":self.id,"title":name}),
            ),
            "delete" => ("delete_conversation", json!({"conversationId":self.id})),
            _ => return,
        };
        self.busy = true;
        self.error = None;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(cmd, args) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.finish_submit(result, w, cx);
            });
        })
        .detach();
        cx.notify();
    }
    fn export(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else {
            return;
        };
        let content = data::export(detail, self.op == "html");
        if self.op == "copy-content" {
            cx.write_to_clipboard(ClipboardItem::new_string(content));
            self.close(w, cx);
            return;
        }
        let filename = format!(
            "会话-{}.{}",
            self.id,
            if self.op == "html" { "html" } else { "md" }
        );
        let directory = std::env::var_os("USERPROFILE")
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        let picker = cx.prompt_for_new_path(&directory, Some(&filename));
        self.busy = true;
        self.error = None;
        cx.spawn_in(w, async move |owner, cx| {
            let result = match picker.await {
                Ok(Ok(Some(path))) => {
                    cx.background_executor()
                        .spawn(async move {
                            std::fs::write(path, content)
                                .map(|_| true)
                                .map_err(|e| e.to_string())
                        })
                        .await
                }
                Ok(Ok(None)) => Ok(false),
                _ => Err("无法打开保存对话框".into()),
            };
            let _ = owner.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(true) => s.close(w, cx),
                    Ok(false) => {}
                    Err(e) => s.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
