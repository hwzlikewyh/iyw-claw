use super::*;
use gpui_kit::component::checkbox::Checkbox;
#[path = "settings_memory_connections.rs"]
mod connections;
#[path = "settings_memory_map_view.rs"]
mod map_view;
#[path = "settings_memory_map_focus.rs"]
mod map_focus;
#[path = "settings_memory_map_evidence.rs"]
mod map_evidence;
#[path = "settings_memory_entry_cloud.rs"]
mod cloud;
#[path = "settings_memory_delete.rs"]
pub(super) mod deletion;
#[path = "settings_memory_history.rs"]
mod history;
#[path = "settings_memory_map.rs"]
mod map;
#[path = "settings_memory_entry_row.rs"]
mod row;
#[path = "settings_memory_entries_view.rs"]
mod view;
const PAGE_SIZE: usize = 100;
const SEARCH_DELAY: Duration = Duration::from_millis(250);
pub(super) struct EditingChanged;
impl EventEmitter<EditingChanged> for Entries {}
pub(super) struct Entries {
    api: Service,
    owner: WeakEntity<Memory>,
    document: &'static str,
    query: Entity<InputState>,
    inactive: bool,
    map: map::Explorer,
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
                s.fetch(true, cx);
            }
        })
        .detach();
        let mut s = Self {
            api,
            owner,
            document,
            query,
            inactive: false,
            map: Default::default(),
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
        self.fetch(false, cx);
    }
    pub(super) fn reset_graph(&mut self, active: bool, cx: &mut Context<Self>) {
        self.map.reset();
        if active {
            self.select_first(cx);
        }
        cx.notify();
    }
    fn fetch(&mut self, debounce: bool, cx: &mut Context<Self>) {
        if self.editing() {
            return;
        }
        self.generation += 1;
        self.map.new_page();
        self.expanded.clear();
        self.loading = true;
        self.error = None;
        self.data = Value::Null;
        let (api, generation) = (self.api.clone(), self.generation);
        let request = json!({"document":self.document,"query":self.query.read(cx).value().as_str(),"offset":self.offset,"includeInactive":self.inactive});
        self.task = Some(cx.spawn(async move |view, cx| {
            if debounce {
                cx.background_executor().timer(SEARCH_DELAY).await;
            }
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>("list_user_memory_entries", json!({"request":request})) })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.loading = false;
                match result {
                    Ok(value) => {
                        let total = value["total"].as_u64().unwrap_or(0) as usize;
                        if s.offset > 0 && s.offset >= total {
                            s.offset = total.saturating_sub(1) / PAGE_SIZE * PAGE_SIZE;
                            s.load(cx);
                            return;
                        }
                        s.map.index(&value);
                        s.data = value;
                        if s.in_map(cx) {
                            s.select_first(cx);
                        }
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn editing(&self) -> bool {
        self.busy || !self.editors.is_empty()
    }
    fn disabled(&self, cx: &App) -> bool {
        self.busy || self.data["readonly"] == true || locked(&self.owner, cx)
    }
    fn edit(&mut self, entry: Value, w: &mut Window, cx: &mut Context<Self>) {
        if self.editing() || self.disabled(cx) || entry["active"] != true {
            return;
        }
        let id = entry["id"].as_str().unwrap_or_default().to_owned();
        let input = cx.new(|cx| {
            TextareaState::new(w, cx).default_value(entry["content"].as_str().unwrap_or_default()).auto_grow(4, 16)
        });
        cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        self.editors.insert(id, input);
        cx.emit(EditingChanged);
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
        cx.emit(EditingChanged);
        self.error = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, json!({"request":request})) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                cx.emit(EditingChanged);
                match result {
                    Ok(_) => {
                        s.editors.clear();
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
