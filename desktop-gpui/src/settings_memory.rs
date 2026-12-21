use super::{form, *};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        input::{Textarea, TextareaState},
        switch::Switch,
        Disableable, Icon, WindowExt,
    },
};
use serde_json::{json, Value};
#[path = "settings_memory_documents.rs"]
mod documents;
#[path = "settings_memory_entries.rs"]
mod entries;
#[path = "settings_memory_panels.rs"]
mod panels;
#[path = "settings_memory_view.rs"]
mod view;
#[path="settings_memory_account.rs"] mod account;
#[path = "settings_memory_cloud_view.rs"]
mod cloud_view;
const DOCUMENTS: [&str; 3] = ["memory", "profile", "soul"];
pub(super) struct Memory {
    api: Service,
    workspace: WeakEntity<Workspace>,
    main: AnyWindowHandle,
    snapshot: Value,
    flags: Value,
    account: account::Account,
    documents: [Entity<TextareaState>; 3],
    changed_documents: [bool; 3],
    content_width: f32,
    active_document: usize,
    mode: documents::Mode,
    loading: bool,
    saving: bool,
    error: Option<String>,
    message: String,
    refresh: bool,
    panels: std::collections::HashMap<panels::Kind, Entity<panels::Panel>>,
    entries: Option<Entity<entries::Entries>>,
}
impl Memory {
    pub(super) fn new(
        (api, workspace, main): (Service, WeakEntity<Workspace>, AnyWindowHandle),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let documents =
            std::array::from_fn(|_| cx.new(|cx| TextareaState::new(w, cx).auto_grow(12, 24)));
        for (index, input) in documents.iter().enumerate() {
            cx.subscribe(input, move |s, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    s.changed_documents[index] = input.read(cx).value().as_str()
                        != s.snapshot["documents"][DOCUMENTS[index]]["content"]
                            .as_str()
                            .unwrap_or_default();
                    cx.notify();
                }
            })
            .detach();
        }
        let mut s = Self {
            api,
            workspace,
            main,
            snapshot: Value::Null,
            flags: Value::Null,
            account: Default::default(),
            documents,
            changed_documents: [false; 3],
            content_width: 0.,
            active_document: 0,
            mode: documents::Mode::List,
            loading: false,
            saving: false,
            error: None,
            message: String::new(),
            refresh: false,
            panels: Default::default(),
            entries: None,
        };
        cx.observe_window_visibility(w, |s: &mut Self, visibility, _, cx| {
            s.watch_cloud(visibility.is_visible(), cx);
        }).detach();
        s.watch_cloud(w.is_visible(), cx);
        s.load(w, cx);
        s
    }
    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.saving || self.editing_entry(cx) {
            return;
        }
        self.loading = true;
        self.refresh = false;
        self.error = None;
        self.panels.clear();
        self.entries = None;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>("get_user_memory_settings", json!({})) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.loading = false;
                if s.account.status["locked"]==true {cx.notify();return;}
                match result {
                    Ok(value) => s.apply(value, w, cx),
                    Err(error) if error == MEMORY_RESTORE_REQUIRED => {
                        s.snapshot = Value::Null;
                        s.error = None;
                    }
                    Err(error) => s.error = Some(error),
                }
                s.create_panels(w, cx);
                if !s.snapshot.is_null() && s.entries.is_none() {
                    s.create_entries(w, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn apply(&mut self, value: Value, w: &mut Window, cx: &mut Context<Self>) {
        self.flags = json!({"perAgent":value["perAgent"],"enabled":value["enabled"],"agentWriteEnabled":value["agentWriteEnabled"],"inheritToSubagents":value["inheritToSubagents"]});
        for (i, key) in DOCUMENTS.into_iter().enumerate() {
            self.flags["access"][key] = value["documents"][key]["enabled"].clone();
            self.documents[i].update(cx, |input, cx| {
                input.set_value(
                    value["documents"][key]["content"]
                        .as_str()
                        .unwrap_or_default(),
                    w,
                    cx,
                )
            });
        }
        self.snapshot = value;
        self.changed_documents = [false; 3];
        self.create_entries(w, cx);
    }
    fn create_panels(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        for kind in panels::Kind::ALL {
            if self.snapshot.is_null() && kind != panels::Kind::Reconciliation {
                continue;
            }
            if !self.snapshot.is_null() && !self.account.advanced && kind!=panels::Kind::Effectiveness {continue;}
            let api = self.api.clone();
            let owner = owner.clone();
            self.panels
                .entry(kind)
                .or_insert_with(|| cx.new(|cx| panels::Panel::new(api, owner, kind, w, cx)));
        }
    }
    fn request(&self, cx: &App) -> Option<Value> {
        if self.snapshot.is_null() {
            return None;
        }
        let mut request = json!({"expectedRevision":self.snapshot["revision"]});
        for key in ["enabled", "agentWriteEnabled", "inheritToSubagents","perAgent"] {
            if self.flags[key] != self.snapshot[key] {
                request[key] = self.flags[key].clone();
            }
        }
        let mut documents = serde_json::Map::new();
        for (i, key) in DOCUMENTS.into_iter().enumerate() {
            let text = self.documents[i].read(cx).value();
            let saved = &self.snapshot["documents"][key];
            let mut delta = json!({"expectedEtag":saved["etag"]});
            if text.as_str() != saved["content"].as_str().unwrap_or_default() {delta["content"]=text.as_str().into();}
            if self.flags["access"][key]!=saved["enabled"] {delta["enabled"]=self.flags["access"][key].clone();}
            if delta.as_object()?.len()>1 { documents.insert(key.into(),delta); }
        }
        if !documents.is_empty() {
            request["documents"] = documents.into();
        }
        (request.as_object()?.len() > 1).then_some(request)
    }
    pub(super) fn dirty(&self, _: &App) -> bool {
        !self.snapshot.is_null()
            && (self.changed_documents.contains(&true)
                || DOCUMENTS.iter().any(|k| self.flags["access"][*k]!=self.snapshot["documents"][*k]["enabled"])
                || ["enabled", "agentWriteEnabled", "inheritToSubagents","perAgent"]
                    .iter()
                    .any(|key| self.flags[*key] != self.snapshot[*key]))
    }
    fn save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some(request) = self.request(cx) else {
            return;
        };
        for key in DOCUMENTS {
            if let Some(content) = request["documents"][key]["content"].as_str() {
                let saved = &self.snapshot["documents"][key];
                if saved["readonly"] == true
                    || markers(saved["content"].as_str().unwrap_or_default()) != markers(content)
                {
                    self.error = Some(label(&["markerProtectedSaveBlocked"]));
                    cx.notify();
                    return;
                }
            }
        }
        self.saving = true;
        self.error = None;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>("update_user_memory_settings", json!({"request":request}))
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.saving = false;
                if s.account.status["locked"]==true {cx.notify();return;}
                match result {
                    Ok(value) => {
                        s.apply(value["settings"].clone(), w, cx);
                        s.snapshot["staleRunningSessions"] =
                            value["affectedRunningSessions"].clone();
                        s.message = label(&["saved"]);
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn reload(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.dirty(cx) {
            self.load(w, cx);
            return;
        }
        let prompt = w.prompt(
            PromptLevel::Warning,
            &label(&["title"]),
            Some(&label(&["discardChangesConfirm"])),
            &["取消", "重新加载"],
            cx,
        );
        cx.spawn_in(w, async move |view, cx| {
            if prompt.await.ok() == Some(1) {
                let _ = view.update_in(cx, |s, w, cx| s.load(w, cx));
            }
        })
        .detach();
    }
    pub(super) fn changed(&mut self, cx: &mut Context<Self>) {
        if !self.dirty(cx) {
            self.refresh = true;
            cx.notify();
        }
    }
}
fn label(path: &[&str]) -> String {
    if let Some(value)=crate::native_language::label("UserMemorySettings",path){return value.to_owned();}
    static TEXT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let mut value = TEXT.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/settings-memory-text.json"))
            .expect("memory messages")
    });
    for key in path {
        value = &value[*key];
    }
    value.as_str().unwrap_or_default().into()
}
fn markers(source: &str) -> Vec<String> {
    source
        .split("<!--")
        .skip(1)
        .filter_map(|part| {
            let (body, _) = part.split_once("-->")?;
            let body = body.trim();
            let id = body.strip_prefix("iyw-memory-")?;
            let hex = id.strip_prefix("fallback-").unwrap_or(id);
            (!hex.is_empty()
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
            .then(|| body.to_owned())
        })
        .collect()
}
fn locked(owner: &WeakEntity<Memory>, cx: &App) -> bool {
    owner
        .upgrade()
        .is_none_or(|s| s.read(cx).saving || s.read(cx).account.busy || s.read(cx).dirty(cx))
}
fn changed(owner: &WeakEntity<Memory>, cx: &mut App) {
    let _ = owner.update(cx, |s, cx| s.changed(cx));
}
