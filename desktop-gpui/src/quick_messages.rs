use super::*;
use gpui_kit::component::{input::TextareaState, notification::Notification, WindowExt};
use serde::Deserialize;
use serde_json::json;
use std::{collections::HashMap, time::Instant};

#[path = "quick_message_list.rs"]
mod list;
#[path = "quick_messages_view.rs"]
mod view;

const SEARCH: &str = "按标题或内容搜索";
const TITLE_HINT: &str = "为此消息取一个简短的标题";
const BODY_HINT: &str = "在此输入消息内容";

#[derive(Clone, Deserialize)]
pub(crate) struct Message {
    pub id: i32,
    pub title: String,
    pub content: String,
}
impl Message {
    pub fn label(&self) -> &str {
        if self.title.is_empty() {
            "未命名"
        } else {
            &self.title
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Operation {
    Load,
    Create,
    Save,
    Delete,
    Order,
}
pub(super) struct QuickMessages {
    api: Service,
    rows: Vec<Message>,
    selected: Option<i32>,
    search: Entity<InputState>,
    title: Entity<InputState>,
    body: Entity<TextareaState>,
    pending: Option<Operation>,
    error: Option<String>,
    delete_error: Option<String>,
    motion: Option<(Instant, HashMap<i32, f32>)>,
    list_scroll: ScrollHandle,
}
impl QuickMessages {
    pub fn new(api: Service, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(w, cx).placeholder(SEARCH));
        let title = cx.new(|cx| InputState::new(w, cx).placeholder(TITLE_HINT));
        let body = cx.new(|cx| TextareaState::new(w, cx).placeholder(BODY_HINT));
        for input in [&search, &title] {
            cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify())
                .detach();
        }
        cx.subscribe(&body, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let mut page = Self {
            api,
            rows: vec![],
            selected: None,
            search,
            title,
            body,
            pending: None,
            error: None,
            delete_error: None,
            motion: None,
            list_scroll: ScrollHandle::new(),
        };
        page.reload(w, cx);
        page
    }
    fn request<R: Send + 'static>(
        &mut self,
        op: Operation,
        w: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Service) -> Result<R, String> + Send + 'static,
        finish: impl FnOnce(&mut Self, Result<R, String>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.pending.is_some() {
            return;
        }
        self.pending = Some(op);
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { work(api) })
                .await;
            let _ = view.update_in(cx, |page, w, cx| {
                page.pending = None;
                finish(page, result, w, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn reload(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.request(
            Operation::Load,
            w,
            cx,
            |api| api.call::<Vec<Message>>("quick_messages_list", json!({})),
            |s, result, w, cx| match result {
                Ok(rows) => {
                    s.rows = rows;
                    if !s.rows.iter().any(|m| Some(m.id) == s.selected) {
                        s.select(s.rows.first().map(|m| m.id), w, cx);
                    }
                }
                Err(e) => s.error = Some(e),
            },
        );
    }
    fn select(&mut self, id: Option<i32>, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected == id {
            return;
        }
        let item = id.and_then(|id| self.rows.iter().find(|m| m.id == id));
        self.selected = item.map(|m| m.id);
        self.title.update(cx, |f, cx| {
            f.set_value(item.map(|m| m.title.clone()).unwrap_or_default(), w, cx)
        });
        self.body.update(cx, |f, cx| {
            f.set_value(item.map(|m| m.content.clone()).unwrap_or_default(), w, cx)
        });
        cx.notify();
    }
    fn is_dirty(&self, cx: &App) -> bool {
        self.rows
            .iter()
            .find(|m| Some(m.id) == self.selected)
            .is_some_and(|m| {
                self.title.read(cx).value().as_ref() != m.title
                    || self.body.read(cx).value().as_ref() != m.content
            })
    }
    fn create(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.request(
            Operation::Create,
            w,
            cx,
            |api| api.call::<Message>("quick_messages_create", json!({"title":"","content":""})),
            |s, result, w, cx| match result {
                Ok(m) => {
                    let id = m.id;
                    s.rows.push(m);
                    s.select(Some(id), w, cx);
                    s.title.update(cx, |f, cx| f.focus(w, cx));
                    w.push_notification(Notification::success("已创建快捷消息"), cx);
                }
                Err(e) => {
                    w.push_notification(Notification::error(format!("创建快捷消息失败：{e}")), cx)
                }
            },
        )
    }
    fn save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        if !self.is_dirty(cx) {
            return;
        }
        let (title, content) = (self.title.read(cx).value(), self.body.read(cx).value());
        self.request(
            Operation::Save,
            w,
            cx,
            move |api| {
                api.call::<Message>(
                    "quick_messages_update",
                    json!({"id":id,"title":title.as_ref(),"content":content.as_ref()}),
                )
            },
            move |s, result, w, cx| match result {
                Ok(m) => {
                    if let Some(row) = s.rows.iter_mut().find(|r| r.id == id) {
                        *row = m;
                    }
                    w.push_notification(Notification::success("已保存快捷消息"), cx);
                }
                Err(e) => {
                    w.push_notification(Notification::error(format!("保存快捷消息失败：{e}")), cx)
                }
            },
        )
    }
    fn remove(&mut self, id: i32, w: &mut Window, cx: &mut Context<Self>) {
        self.delete_error = None;
        self.request(
            Operation::Delete,
            w,
            cx,
            move |api| api.call::<()>("quick_messages_delete", json!({"id":id})),
            move |s, result, w, cx| match result {
                Ok(()) => {
                    s.rows.retain(|m| m.id != id);
                    if s.selected == Some(id) {
                        s.select(s.rows.first().map(|m| m.id), w, cx);
                    }
                    w.close_dialog(cx);
                    w.push_notification(Notification::success("已删除快捷消息"), cx);
                }
                Err(e) => {
                    s.delete_error = Some(format!("删除快捷消息失败：{e}"));
                    w.refresh();
                }
            },
        )
    }
    fn reorder(&mut self, source: i32, target: i32, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() || source == target {
            return;
        }
        let visible = self.visible(cx);
        let Some(from) = visible.iter().position(|&id| id == source) else {
            return;
        };
        let Some(to) = visible.iter().position(|&id| id == target) else {
            return;
        };
        let mut next = visible.clone();
        next.remove(from);
        next.insert(to, source);
        let indices: HashMap<_, _> = visible.into_iter().zip(next).collect();
        let previous = self.rows.iter().map(|r| r.id).collect::<Vec<_>>();
        let order = previous
            .iter()
            .map(|id| *indices.get(id).unwrap_or(id))
            .collect::<Vec<_>>();
        self.apply_order(&order, cx);
        self.request(
            Operation::Order,
            w,
            cx,
            move |api| api.call::<()>("quick_messages_reorder", json!({"ids":order})),
            move |s, result, w, cx| {
                if let Err(e) = result {
                    s.apply_order(&previous, cx);
                    w.push_notification(Notification::error(format!("保存顺序失败：{e}")), cx);
                    s.reload(w, cx);
                }
            },
        );
    }
    fn visible(&self, cx: &App) -> Vec<i32> {
        let q = self.search.read(cx).value().trim().to_lowercase();
        self.rows
            .iter()
            .filter(|m| {
                q.is_empty()
                    || m.title.to_lowercase().contains(&q)
                    || m.content.to_lowercase().contains(&q)
            })
            .map(|m| m.id)
            .collect()
    }
}
