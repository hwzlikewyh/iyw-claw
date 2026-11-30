use crate::{service::Service, workspace::Workspace};
use gpui_kit::{
    component::input::{InputEvent, TextareaState},
    *,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::VecDeque;

#[path = "side_question_workspace.rs"]
mod integration;
pub(crate) use integration::{parse, SideQuestions};
#[path = "side_question_view.rs"]
mod view;

const HISTORY_LIMIT: usize = 20;
const MAX_QUESTION_BYTES: usize = 32_768;
const UNAVAILABLE: &str = "当前连接暂不支持原生侧问。请先开始会话或使用支持的运行时。";

pub(crate) fn command_text(content: &gpui_kit::component::input::InputContent) -> &str {
    let mut start = 0;
    for span in content.tokens() {
        let range = span.range();
        if !content.text()[start..range.start].trim().is_empty()
            || crate::composer_sources::source(span.token()).is_none()
        {
            break;
        }
        start = range.end;
    }
    &content.text()[start..]
}

#[derive(Clone, PartialEq, Eq)]
struct Binding {
    connection: String,
    session: String,
}

impl Binding {
    fn request(&self, action: &str, id: Option<&str>, question: Option<&str>) -> Value {
        json!({
            "connectionId": self.connection,
            "request": {"sessionId": self.session, "action": action, "requestId": id, "question": question}
        })
    }
}

#[derive(Deserialize)]
struct Reply {
    supported: Option<bool>,
    response: Option<String>,
    #[serde(default)]
    synthetic: bool,
    #[serde(default)]
    cancelled: bool,
}

enum Answer {
    Running,
    Completed(String),
    Failed(String),
    Cancelled,
}
struct Entry {
    id: String,
    question: String,
    answer: Answer,
}

pub(crate) struct SidePanel {
    owner: WeakEntity<Workspace>,
    api: Option<Service>,
    binding: Option<Binding>,
    input: Entity<TextareaState>,
    history: VecDeque<Entry>,
    active: Option<String>,
    cancelling: bool,
    supported: bool,
    checking: bool,
    error: Option<String>,
    scroll: ScrollHandle,
}

impl SidePanel {
    fn new(
        owner: WeakEntity<Workspace>,
        api: Option<Service>,
        binding: Option<Binding>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| TextareaState::new(w, cx).placeholder("顺便问一句，不打断主任务…"));
        cx.subscribe(&input, |_, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        cx.on_release(|s, cx| s.abandon(cx)).detach();
        let mut panel = Self {
            owner,
            api,
            binding,
            input,
            history: VecDeque::new(),
            active: None,
            cancelling: false,
            supported: false,
            checking: false,
            error: None,
            scroll: ScrollHandle::new(),
        };
        panel.probe(cx);
        panel
    }

    fn probe(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        let (Some(api), Some(binding)) = (self.api.clone(), self.binding.clone()) else { return };
        self.checking = true;
        self.error = None;
        cx.spawn(async move |panel, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Reply>("acp_side_question", binding.request("capabilities", None, None))
                })
                .await;
            let _ = panel.update(cx, |s, cx| {
                s.checking = false;
                match result {
                    Ok(reply) => s.supported = reply.supported == Some(true),
                    Err(err) => {
                        s.supported = false;
                        s.error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ask(&mut self, question: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if self.active.is_some() {
            return Err("已有侧问正在运行。".into());
        }
        if !self.supported {
            return Err(UNAVAILABLE.into());
        }
        let (Some(api), Some(binding)) = (self.api.clone(), self.binding.clone()) else {
            return Err(UNAVAILABLE.into());
        };
        let question = question.trim();
        if question.is_empty() || question.len() > MAX_QUESTION_BYTES {
            return Err(format!("侧问内容须为 1 至 {MAX_QUESTION_BYTES} 字节。"));
        }
        let id = uuid::Uuid::new_v4().to_string();
        let request = binding.request("ask", Some(&id), Some(question));
        self.active = Some(id.clone());
        self.error = None;
        if self.history.len() == HISTORY_LIMIT {
            self.history.pop_front();
        }
        self.history.push_back(Entry { id: id.clone(), question: question.into(), answer: Answer::Running });
        self.scroll.scroll_to_bottom();
        cx.spawn(async move |panel, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let result = api.call::<Reply>("acp_side_question", request);
                    if result.is_err() {
                        cancel_call(&api, &binding, &id);
                    }
                    (id, result)
                })
                .await;
            let _ = panel.update(cx, |s, cx| s.finish(result, cx));
        })
        .detach();
        cx.notify();
        Ok(())
    }

    fn finish(&mut self, (id, result): (String, Result<Reply, String>), cx: &mut Context<Self>) {
        if self.active.as_ref() != Some(&id) {
            return;
        }
        self.active = None;
        self.cancelling = false;
        if let Some(entry) = self.history.back_mut().filter(|e| e.id == id) {
            entry.answer = match result {
                Ok(r) if r.cancelled => Answer::Cancelled,
                Ok(r) if r.synthetic => {
                    Answer::Failed(r.response.unwrap_or_else(|| "原生侧问未返回回答。".into()))
                }
                Ok(r) => r
                    .response
                    .map(Answer::Completed)
                    .unwrap_or_else(|| Answer::Failed("原生侧问未返回回答。".into())),
                Err(e) => Answer::Failed(e),
            };
        }
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.cancelling {
            return;
        }
        let (Some(api), Some(binding), Some(id)) =
            (self.api.clone(), self.binding.clone(), self.active.clone())
        else {
            return;
        };
        self.cancelling = true;
        cx.spawn(async move |panel, cx| {
            let request = binding.request("cancel", Some(&id), None);
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>("acp_side_question", request) })
                .await;
            let _ = panel.update(cx, |s, cx| {
                if s.active.as_ref() == Some(&id) {
                    if let Err(err) = result {
                        s.cancelling = false;
                        s.error = Some(err);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn abandon(&mut self, cx: &App) {
        if let (Some(api), Some(binding), Some(id)) =
            (self.api.clone(), self.binding.clone(), self.active.take())
        {
            cx.background_executor()
                .spawn(async move {
                    cancel_call(&api, &binding, &id);
                })
                .detach();
        }
    }
}

fn cancel_call(api: &Service, binding: &Binding, id: &str) {
    if api.call::<Value>("acp_side_question", binding.request("cancel", Some(id), None)).is_err() {
        eprintln!("侧问取消请求未收到确认，request_id={id}");
    }
}
