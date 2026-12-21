use crate::{
    appearance::Colors,
    dialog_controls::text,
    motion::DialogLayout,
    native_dialog::NativeDialog,
    service::{Project, Service},
    workspace::Workspace,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use serde_json::{json, Value};
use std::{rc::Rc, time::Duration};
#[path = "search_data.rs"]
mod data;
#[path = "search_view.rs"]
mod view;
pub(crate) use data::Artifact;
use data::{Hit, Request, Results};
gpui_kit::actions!(workspace_search, [ToggleSearch]);
const DEBOUNCE: Duration = Duration::from_millis(300);

struct Search {
    api: Service,
    owner: WeakEntity<Workspace>,
    modal: Option<WeakEntity<NativeDialog>>,
    input: Entity<InputState>,
    scope: Option<Project>,
    agents: Vec<(String, String)>,
    agent: Option<String>,
    files: bool,
    rows: Results,
    cursors: Vec<Option<Value>>,
    page: usize,
    selected: usize,
    loading: Option<Task<()>>,
    choosing: bool,
    revision: u64,
    error: Option<String>,
    scroll: ScrollHandle,
}

impl Workspace {
    pub fn search_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(modal) = self.native_dialogs.last() {
            if modal.read(cx).is_search() {
                NativeDialog::dismiss(&modal.downgrade(), w, cx);
            }
            return;
        }
        if self.dialog_count > 0 {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let scope = self.project.clone().filter(|_| !self.home.independent);
        let mut agents = Vec::new();
        for c in &self.sessions {
            if scope.as_ref().is_some_and(|p| p.id != c.folder_id)
                || agents.iter().any(|(key, _)| key == &c.agent_type)
            {
                continue;
            }
            let name = self
                .agents
                .iter()
                .find(|a| a.agent_type == c.agent_type)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| crate::session_manager::builtin_name(&c.agent_type)
                    .unwrap_or("其他智能体").to_owned());
            agents.push((c.agent_type.clone(), name));
        }
        const ORDER: [&str; 13] = [
            "codex",
            "hermes",
            "open_code",
            "open_claw",
            "code_buddy",
            "claude_code",
            "gemini",
            "cline",
            "kimi_code",
            "pi",
            "grok",
            "cursor",
            "deepseek",
        ];
        agents.sort_by_key(|(key, _)| {
            (
                ORDER.iter().position(|a| a == key).unwrap_or(usize::MAX),
                key.clone(),
            )
        });
        let input = cx.new(|cx| InputState::new(w, cx).placeholder("搜索会话或历史消息..."));
        let owner = cx.weak_entity();
        let search = cx.new(|cx| {
            cx.subscribe_in(
                &input,
                w,
                |s: &mut Search, _, e: &InputEvent, w, cx| match e {
                    InputEvent::Change => s.reset(cx),
                    InputEvent::PressEnter { .. } => s.choose(s.selected, w, cx),
                    _ => {}
                },
            )
            .detach();
            Search {
                api,
                owner,
                modal: None,
                input: input.clone(),
                scope,
                agents,
                agent: None,
                files: false,
                rows: Results::default(),
                cursors: vec![None],
                page: 1,
                selected: 0,
                loading: None,
                choosing: false,
                revision: 0,
                error: None,
                scroll: ScrollHandle::new(),
            }
        });
        let content = search.clone();
        let modal = self.open_native_dialog(
            (
                DialogLayout::Search,
                "搜索",
                Rc::new(move |_, _| content.clone().into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        );
        search.update(cx, |s, _| s.modal = Some(modal.downgrade()));
        input.update(cx, |f, cx| f.focus(w, cx));
    }
}
impl Search {
    fn reset(&mut self, cx: &mut Context<Self>) {
        self.cursors = vec![None];
        self.page = 1;
        self.refresh(cx);
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.loading.take();
        self.revision += 1;
        self.choosing = false;
        self.rows = Results::default();
        self.error = None;
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        let query = self.input.read(cx).value().trim().to_owned();
        if !self.files && query.is_empty() && self.agent.is_none() {
            cx.notify();
            return;
        }
        let request = Request {
            folder: self.scope.as_ref().map(|p| p.id),
            agent: self.agent.clone(),
            query,
            cursor: self.cursors.last().cloned().flatten(),
            page: self.page,
        };
        let api = self.api.clone();
        let files = self.files;
        self.loading = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let result = cx
                .background_executor()
                .spawn(async move {
                    if files {
                        request.artifacts(&api)
                    } else {
                        request.conversations(&api)
                    }
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.loading = None;
                match result {
                    Ok(page) => s.rows = page,
                    Err(message) => s.error = Some(message),
                }
                cx.notify()
            });
        }));
        cx.notify();
    }
    fn turn_page(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.loading.is_some() {
            return;
        }
        if forward {
            if self.files {
                if self.page >= self.rows.total_pages {
                    return;
                }
            } else if let Some(cursor) = self.rows.next.clone() {
                self.cursors.push(Some(cursor));
            } else {
                return;
            }
            self.page += 1;
        } else if self.page > 1 {
            self.page -= 1;
            if !self.files {
                self.cursors.pop();
            }
        } else {
            return;
        }
        self.refresh(cx);
    }
    fn set_tab(&mut self, files: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.files != files {
            self.files = files;
            self.reset(cx);
        }
        self.input.update(cx, |f, cx| {
            f.set_placeholder(
                if files {
                    "搜索文件、目录或成果..."
                } else {
                    "搜索会话或历史消息..."
                },
                w,
                cx,
            );
            f.focus(w, cx);
        });
    }
    fn choose(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.choosing {
            return;
        }
        let Some(hit) = self.rows.rows.get(index).cloned() else {
            return;
        };
        let Some(modal) = self.modal.clone() else {
            return;
        };
        if let Hit::Artifact(a) = hit {
            self.choosing = true;
            self.loading.take();
            let api = self.api.clone();
            w.defer(cx, move |w, cx| {
                crate::artifact_dialog::open(modal, api, a, w, cx);
            });
            return;
        }
        let Hit::Chat(chat) = hit else { return };
        self.choosing = true;
        let revision = self.revision;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Project>("get_folder", json!({"folderId":chat.folder_id}))
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.revision != revision {
                    return;
                }
                s.choosing = false;
                if modal.upgrade().is_none_or(|m| m.read(cx).is_closing()) {
                    return;
                }
                match result {
                    Ok(project) => {
                        let selected = s.owner.update(cx, |o, cx| {
                            if o.pending || o.busy {
                                return false;
                            }
                            o.show_sidebar_session(project, chat, w, cx);
                            true
                        });
                        if selected.unwrap_or(false) {
                            NativeDialog::dismiss(&modal, w, cx);
                        } else {
                            s.error = Some("当前会话正在提交，请稍后重试".into());
                        }
                    }
                    Err(e) => s.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
