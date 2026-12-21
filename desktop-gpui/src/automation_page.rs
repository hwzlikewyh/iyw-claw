use crate::{appearance::Colors, dialog_controls::text, service::Service, workspace::Workspace};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    *,
};
use serde_json::{json, Value};

#[path = "automation_page_actions.rs"]
mod actions;
#[path = "automation_editor.rs"]
mod editor;
#[path = "automation_page_events.rs"]
mod events;
pub(crate) use events::read_change;
#[path = "automation_page_filters.rs"]
mod filters;
#[path = "automation_page_records.rs"]
mod records;
#[path = "automation_templates.rs"]
mod templates;
#[path = "automation_page_view.rs"]
mod view;
#[path = "automation_task_view.rs"] mod tasks;
#[path = "automation_task_card.rs"] mod card;
#[path = "automation_notification.rs"] mod notification;
const PAGE_SIZE: usize = 50;
fn unseen(tasks:&[Value])->u64 {
    tasks.iter().map(|task|task["unseen_failures"].as_u64().unwrap_or_default()).sum()
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Tasks,
    Runs,
    Detail(i32),
    Gallery,
}
pub(crate) struct Automations {
    api: Service,
    owner: WeakEntity<Workspace>,
    tasks: Vec<Value>,
    runs: Vec<Value>,
    folders: Vec<Value>,
    total: usize,
    offset: usize,
    screen: Screen,
    search: Entity<InputState>,
    filters: [String; 4],
    enabled: Option<bool>,
    loading: bool,
    busy: bool,
    error: Option<String>,
    notice: Option<String>,
    request: u64,
    query: Option<Task<()>>,
    confirmation: Option<(&'static str, Value, String)>,
    editor: Option<Entity<editor::Editor>>,
    templates: Vec<Value>,
    watch: Option<Task<()>>,
    confirm_focus: FocusHandle,
    restore_focus: Option<FocusHandle>,
    retry_choices: Vec<i32>,
    channels: Vec<Value>,
    notification: Option<(Value,Option<i32>)>,
    width: Pixels,
}
fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn id(v: &Value) -> i32 {
    v["id"].as_i64().unwrap_or_default() as i32
}

impl Workspace {
    pub(crate) fn automation_from_conversation(
        &mut self,
        id: i32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_automations(w, cx);
        let Some((_, crate::workspace_pages::Page::Native(view))) = &self.page_view else {
            return;
        };
        let Ok(page) = view.clone().downcast::<Automations>() else {
            return;
        };
        page.update(cx, |s, cx| {
            let api = s.api.clone();
            s.busy = true;
            cx.spawn_in(w, async move |page, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        api.call::<Value>(
                            "automation_draft_from_conversation",
                            json!({"conversationId":id}),
                        )
                    })
                    .await;
                let _ = page.update_in(cx, |s, w, cx| {
                    s.busy = false;
                    match result {
                        Ok(source) => s.edit(
                            Some(json!({
                                "name":source["name"],"agent_type":source["agentType"],
                                "root_folder_id":source["rootFolderId"],
                                "config":{"display_text":source["prompt"],"config_values":{}}
                            })),
                            w,
                            cx,
                        ),
                        Err(error) => s.error = Some(error),
                    }
                    cx.notify();
                });
            })
            .detach();
        });
    }
    pub(crate) fn open_automations(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else {
            return;
        };
        self.page_request.take();
        self.preview.take();
        self.file_task.take();
        self.status.clear();
        let owner = cx.weak_entity();
        let page = cx.new(|cx| Automations::new(api, owner, w, cx));
        self.page_view = Some((
            "定时任务".into(),
            crate::workspace_pages::Page::Native(page.into()),
        ));
        cx.notify();
    }
}
impl Automations {
    fn new(
        api: Service,
        owner: WeakEntity<Workspace>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(w, cx).placeholder("搜索任务名称"));
        cx.subscribe(&search, |s, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                s.filter_changed(cx);
            }
        })
        .detach();
        let mut state = Self {
            api,
            owner,
            search,
            tasks: vec![],
            runs: vec![],
            folders: vec![],
            total: 0,
            offset: 0,
            screen: Screen::Tasks,
            filters: Default::default(),
            enabled: None,
            loading: false,
            busy: false,
            error: None,
            notice: None,
            request: 0,
            query: None,
            confirmation: None,
            editor: None,
            templates: vec![],
            watch: None,
            confirm_focus: cx.focus_handle(),
            restore_focus: None,
            retry_choices: vec![],
            channels: vec![],
            notification: None,
            width: px(0.),
        };
        state.reload(cx);
        state.watch_events(cx);
        state
    }
    fn change_screen(&mut self, screen: Screen, w: &mut Window, cx: &mut Context<Self>) {
        self.screen = screen;
        self.offset = 0;
        self.filters = Default::default();
        self.search.update(cx, |s, cx| s.set_value("", w, cx));
        self.reload(cx);
    }
    fn filter_changed(&mut self, cx: &mut Context<Self>) {
        self.offset = 0;
        if self.screen == Screen::Tasks {
            cx.notify();
        } else {
            self.reload(cx);
        }
    }
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.request += 1;
        let request = self.request;
        let api = self.api.clone();
        let selected = match self.screen {
            Screen::Detail(id) => Some(id),
            _ => self.filters[3].parse().ok(),
        };
        let query = matches!(self.screen, Screen::Runs | Screen::Detail(_)).then(|| json!({"automationId":selected,"folderId":self.filters[2].parse::<i32>().ok(),
            "status":nonempty(&self.filters[0]),"trigger":nonempty(&self.filters[1]),
            "search":self.search.read(cx).value().to_string(),"offset":self.offset}));
        self.loading = true;
        self.query = Some(cx.spawn(async move |owner, cx| {
            let executor = cx.background_executor();
            let tasks = api.read_async(executor, "automation_list", json!({}));
            let folders = api.read_async(executor, "list_open_folder_details", json!({}));
            let channels = api.read_async(executor, "list_chat_channels", json!({}));
            let history = query.map(|query| {
                api.read_async::<Value>(executor, "automation_run_history", json!({"query":query}))
            });
            let result = async {
                let history = match history {
                    Some(request) => Some(request.await?),
                    None => None,
                };
                let mut tasks:Vec<Value> = tasks.await?;
                let mut badge=unseen(&tasks);
                if badge>0 && api.read_async::<Value>(executor,"automation_mark_seen",json!({})).await.is_ok(){
                    badge=0;
                    for task in &mut tasks {task["unseen_failures"]=0.into();}
                }
                Ok::<_, String>((tasks, folders.await?, history, channels.await?,badge))
            }.await;
            let _ = owner.update(cx, |s, cx| {
                if s.request != request {
                    return;
                }
                s.loading = false;
                s.query = None;
                match result {
                    Ok((tasks, folders, history, channels,badge)) => {
                        let _=s.owner.update(cx,|work,cx|{
                            work.home.automation_request=work.home.automation_request.wrapping_add(1);
                            if work.home.automation_badge!=badge {work.home.automation_badge=badge;cx.notify();}
                        });
                        s.tasks = tasks;
                        s.folders = folders;
                        s.channels = channels;
                        s.total = history.as_ref().and_then(|data| data["total"].as_u64()).unwrap_or(0) as usize;
                        s.runs = history.and_then(|mut data| match data["runs"].take() {
                            Value::Array(runs) => Some(runs),
                            _ => None,
                        }).unwrap_or_default();
                        s.error = None;
                    }
                    Err(error) => {
                        eprintln!("读取定时任务失败：{error}");
                        s.error = Some(error);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn selected_task(&self) -> Option<&Value> {
        let Screen::Detail(selected) = self.screen else {
            return None;
        };
        self.tasks.iter().find(|task| id(task) == selected)
    }
    fn folder_name(&self, task: &Value) -> String {
        task["config"]["label_snapshot"]["folder_label"]
            .as_str()
            .or_else(|| {
                self.folders
                    .iter()
                    .find(|f| f["id"] == task["root_folder_id"])
                    .map(|f| s(f, "name"))
            })
            .unwrap_or("任务专属文件夹")
            .into()
    }
}
fn nonempty(value: &str) -> Option<&str> {
    (!value.is_empty()).then_some(value)
}
