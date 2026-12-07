use super::*;
use gpui_kit::component::checkbox::Checkbox;
#[path = "settings_memory_delete.rs"]
pub(super) mod deletion;
#[path = "settings_memory_history.rs"]
mod history;
#[path = "settings_memory_entry_row.rs"]
mod row;
#[path = "settings_memory_entries_view.rs"]
mod view;
const PAGE_SIZE: usize = 100;
pub(super) struct Entries {
    api: Service,
    owner: WeakEntity<Memory>,
    document: &'static str,
    query: Entity<InputState>,
    inactive: bool,
    offset: usize,
    data: Value,
    loading: bool,
    busy: bool,
    error: Option<String>,
    generation: u64,
    task: Option<Task<()>>,
    editors: std::collections::HashMap<String, Entity<TextareaState>>,
    expanded: std::collections::HashSet<String>,
}
impl Entries {
    pub(super) fn new(
        api: Service,
        owner: WeakEntity<Memory>,
        document: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(label(&["entries", "search"])));
        cx.subscribe(&query, |s, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.offset = 0;
                s.load(cx);
            }
        })
        .detach();
        let mut s = Self {
            api,
            owner,
            document,
            query,
            inactive: false,
            offset: 0,
            data: Value::Null,
            loading: false,
            busy: false,
            error: None,
            generation: 0,
            task: None,
            editors: Default::default(),
            expanded: Default::default(),
        };
        s.load(cx);
        s
    }
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.generation += 1;
        self.loading = true;
        self.error = None;
        self.data = Value::Null;
        let (api, generation) = (self.api.clone(), self.generation);
        let request = json!({"document":self.document,"query":self.query.read(cx).value().as_str(),"offset":self.offset,"includeInactive":self.inactive});
        self.task = Some(cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>("list_user_memory_entries", json!({"request":request}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.loading = false;
                match result {
                    Ok(value) => {
                        s.data = value;
                        s.editors.clear();
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn disabled(&self, cx: &App) -> bool {
        self.busy || self.data["readonly"] == true || locked(&self.owner, cx)
    }
    fn edit(&mut self, entry: Value, w: &mut Window, cx: &mut Context<Self>) {
        if self.disabled(cx) || entry["active"] != true {
            return;
        }
        let id = entry["id"].as_str().unwrap_or_default().to_owned();
        let input = cx.new(|cx| {
            TextareaState::new(w, cx)
                .default_value(entry["content"].as_str().unwrap_or_default())
                .auto_grow(4, 16)
        });
        cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        self.editors.insert(id, input);
        cx.notify();
    }
    fn save_entry(&mut self, entry: &Value, cx: &mut Context<Self>) {
        if self.disabled(cx) {
            return;
        }
        let Some(input) = self.editors.get(entry["id"].as_str().unwrap_or_default()) else {
            return;
        };
        let content = input.read(cx).value();
        if content.trim().is_empty() {
            return;
        }
        let request = json!({"document":self.document,"oldContent":entry["content"],"newContent":content.as_str(),"expectedEtag":self.data["documentEtag"]});
        self.run(("correct_user_memory", request), cx);
    }
    fn toggle(&mut self, entry: &Value, cx: &mut Context<Self>) {
        if self.disabled(cx) {
            return;
        }
        let request = json!({"id":entry["id"],"document":self.document,"expectedRevision":self.data["revision"],"active":entry["active"]!=true});
        self.run(("set_user_memory_entry_status", request), cx);
    }
    fn run(&mut self, (command, request): (&'static str, Value), cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, json!({"request":request})) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(_) => {
                        s.load(cx);
                        changed(&s.owner, cx);
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
