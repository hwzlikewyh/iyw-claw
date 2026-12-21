use super::*;
use gpui_kit::component::input::{Textarea, TextareaState};
#[path = "automation_bot_target.rs"]
mod bot;
#[path = "automation_editor_draft.rs"]
mod draft;
#[path = "automation_editor_options.rs"]
mod options;
#[path = "automation_editor_schedule.rs"]
mod schedule;
#[path = "automation_editor_view.rs"]
mod view;

pub(super) struct Editor {
    page: WeakEntity<Automations>,
    api: Service,
    original: Value,
    name: Entity<InputState>,
    prompt: Entity<TextareaState>,
    cron: Entity<InputState>,
    timezone: String,
    agent: String,
    folder: Option<i32>,
    channel: Option<i32>,
    groups: Vec<Value>,
    target: Option<Value>,
    folders: Vec<Value>,
    channels: Vec<Value>,
    agents: Vec<crate::service::Agent>,
    models: Vec<crate::selector_data::Model>,
    config: Value,
    busy: bool,
    loading: bool,
    error: Option<String>,
    next: Option<String>,
    revision: u64,
    preview: Option<Task<()>>,
    cadence: schedule::Schedule,
    time: Entity<InputState>,
}
struct EditorInputs {
    name: Entity<InputState>,
    prompt: Entity<TextareaState>,
    cron: Entity<InputState>,
    cadence: schedule::Schedule,
    time: Entity<InputState>,
}
impl Automations {
    pub(super) fn edit(&mut self, task: Option<Value>, w: &mut Window, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let page = cx.weak_entity();
        let folders = self.folders.clone();
        self.editor = Some(
            cx.new(|cx| Editor::new((api, page, folders), task.unwrap_or(Value::Null), w, cx)),
        );
        cx.notify();
    }
}
impl Editor {
    fn initial(
        (api, page, folders): (Service, WeakEntity<Automations>, Vec<Value>),
        original: Value,
        controls: EditorInputs,
    ) -> Self {
        let EditorInputs {
            name,
            prompt,
            cron,
            cadence,
            time,
        } = controls;
        Self {
            page,
            api,
            agent: original["agent_type"]
                .as_str()
                .unwrap_or("claude_code")
                .into(),
            folder: original["root_folder_id"].as_i64().map(|v| v as i32),
            channel: original["config"]["notification_channel_id"]
                .as_i64()
                .map(|v| v as i32),
            timezone: original["timezone"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(schedule::local_zone),
            groups: Vec::new(),
            target:original["config"]["bot_target"].is_object().then(||original["config"]["bot_target"].clone()),
            config: original["config"].clone(),
            original,
            name,
            prompt,
            cron,
            folders,
            channels: vec![],
            agents: vec![],
            models: vec![],
            busy: false,
            loading: true,
            error: None,
            next: None,
            revision: 0,
            preview: None,
            cadence,
            time,
        }
    }
    fn new(
        (api, page, folders): (Service, WeakEntity<Automations>, Vec<Value>),
        original: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = cx.new(|cx| {
            InputState::new(w, cx)
                .placeholder("自动化名称")
                .default_value(s(&original, "name"))
        });
        let prompt = cx.new(|cx| TextareaState::new(w, cx).placeholder("描述希望自动完成的任务"));
        prompt.update(cx, |s, cx| {
            s.set_value(super::s(&original["config"], "display_text"), w, cx)
        });
        let cron_value = original["cron"].as_str().unwrap_or("0 9 * * 1-5");
        let cron = cx.new(|cx| InputState::new(w, cx).default_value(cron_value));
        let (cadence, clock) = schedule::Schedule::parse(cron_value);
        let time = cx.new(|cx| InputState::new(w, cx).default_value(clock));
        let mut state = Self::initial(
            (api, page, folders),
            original,
            EditorInputs {
                name,
                prompt,
                cron,
                cadence,
                time,
            },
        );
        cx.subscribe(&state.cron, |s, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                s.preview_schedule(cx)
            }
        })
        .detach();
        cx.subscribe_in(&state.time, w, |s, _, e, w, cx| {
            if matches!(e, InputEvent::Change) {
                s.schedule_changed(w, cx)
            }
        })
        .detach();
        state.load_targets(cx);
        state.load_options(cx);
        state.preview_schedule(cx);
        state
    }
    fn preview_schedule(&mut self, cx: &mut Context<Self>) {
        let cron = self.cron.read(cx).value().to_string();
        let timezone = self.timezone.clone();
        let api = self.api.clone();
        self.next = None;
        self.preview = Some(cx.spawn(async move |owner, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(300))
                .await;
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Option<String>>(
                        "automation_compute_next_run",
                        json!({"cron":cron,"timezone":timezone}),
                    )
                })
                .await;
            let _ = owner.update(cx, |s, cx| {
                s.next = result.ok().flatten();
                s.preview = None;
                cx.notify();
            });
        }));
    }
    fn close(&self, cx: &mut App) {
        let _ = self.page.update(cx, |s, cx| {
            s.editor = None;
            cx.notify();
        });
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        let draft = match self.draft(cx) {
            Ok(d) => d,
            Err(e) => {
                self.error = Some(e);
                cx.notify();
                return;
            }
        };
        let api = self.api.clone();
        let existing = self.original["id"].as_i64();
        self.busy = true;
        self.error = None;
        cx.spawn(async move |editor, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { persist(api, existing, draft) })
                .await;
            let _ = editor.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(task) => {
                        let _ = s.page.update(cx, |p, cx| {
                            p.editor = None;
                            p.screen = Screen::Detail(id(&task));
                            p.reload(cx);
                        });
                    }
                    Err(e) => {
                        eprintln!("保存原生自动化失败：{e}");
                        s.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

fn persist(api: Service, existing: Option<i64>, draft: Value) -> Result<Value, String> {
    let next: Option<String> = api.call(
        "automation_compute_next_run",
        json!({"cron":draft["cron"],"timezone":draft["timezone"]}),
    )?;
    if next.is_none() {
        return Err("运行计划没有下一次执行时间".into());
    }
    if let Some(id) = existing {
        api.call::<Value>("automation_update", json!({"id":id,"draft":draft}))
    } else {
        api.call::<Value>("automation_create", json!({"draft":draft}))
    }
}
