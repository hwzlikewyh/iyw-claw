use super::{form, preferences::Preferences, *};
use gpui_kit::{
    assets::IconName,
    component::button::{Button, ButtonVariants},
};

const DEFAULT_SEND: &str = "enter";

pub(crate) fn send_key(cx: &App) -> &str {
    cx.try_global::<Preferences>()
        .and_then(|prefs| prefs.shortcuts.get("send_message"))
        .map(String::as_str)
        .unwrap_or(DEFAULT_SEND)
}

pub(crate) fn send_hint(label: &str, cx: &App) -> String {
    format!("{label}  {}", view::display_key(send_key(cx)))
}

pub(crate) const KEYS: [(&str, &str, &str); 12] = [
    ("toggle_search", "打开搜索", "mod+k"),
    ("toggle_sidebar", "切换左侧边栏", "mod+b"),
    ("toggle_aux_panel", "切换右侧面板", "mod+e"),
    ("new_conversation", "新建会话", "mod+t"),
    ("open_folder", "添加项目", "mod+o"),
    ("open_settings", "打开设置", "mod+,"),
    ("close_current_tab", "关闭当前标签", "mod+w"),
    ("close_all_file_tabs", "关闭全部文件标签", "mod+shift+w"),
    ("next_tab", "下一个标签页", "mod+tab"),
    ("prev_tab", "上一个标签页", "mod+shift+tab"),
    ("send_message", "发送消息", DEFAULT_SEND),
    ("newline_in_message", "消息换行", "shift+enter"),
];
#[derive(Clone, Default, PartialEq, gpui_kit::Action)]
#[action(namespace=native_settings,no_json)]
pub(crate) struct Dispatch {
    pub id: String,
}
pub(super) struct Shortcuts {
    recording: Option<&'static str>,
    focus: FocusHandle,
    error: Option<String>,
}
impl Shortcuts {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            recording: None,
            focus: cx.focus_handle(),
            error: None,
        }
    }
    fn record(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.recording else {
            return;
        };
        w.prevent_default();
        cx.stop_propagation();
        if event.is_held {
            return;
        }
        if event.keystroke.key == "escape" {
            self.recording = None;
            cx.notify();
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if matches!(key, "shift" | "control" | "alt" | "command" | "fn") {
            return;
        }
        let input = matches!(id, "send_message" | "newline_in_message");
        if !input && !(modifiers.control || modifiers.platform || modifiers.alt) {
            return;
        }
        let mut parts = Vec::new();
        if if cfg!(target_os = "macos") {
            modifiers.platform
        } else {
            modifiers.control
        } {
            parts.push("mod");
        } else if modifiers.control {
            parts.push("ctrl");
        }
        if modifiers.alt {
            parts.push("alt");
        }
        if modifiers.shift {
            parts.push("shift");
        }
        parts.push(key);
        let value = parts.join("+");
        let mut prefs = Preferences::current(cx);
        if let Some((_, label, _)) = KEYS.iter().find(|(other, _, default)| {
            *other != id
                && prefs
                    .shortcuts
                    .get(*other)
                    .map(String::as_str)
                    .unwrap_or(default)
                    == value
        }) {
            self.error = Some(format!("该组合已用于“{label}”"));
            cx.notify();
            return;
        }
        prefs.shortcuts.insert(id.into(), value);
        match prefs.save(cx) {
            Ok(()) => {
                install(cx);
                self.recording = None;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }
}
#[path = "settings_shortcuts_view.rs"]
mod view;
pub(crate) fn install(cx: &mut App) {
    let preferences = Preferences::current(cx);
    let retained: Vec<_> = cx
        .key_bindings()
        .borrow()
        .bindings()
        .filter(|b| !b.action().as_any().is::<Dispatch>())
        .cloned()
        .collect();
    let mut masks = Vec::new();
    let mut additions = Vec::new();
    for (id, _, default) in KEYS {
        let input = matches!(id, "send_message" | "newline_in_message");
        let context = if input {
            "NativeComposer > Input"
        } else {
            "NativeWorkspace"
        };
        let predicate = KeyBindingContextPredicate::parse(context)
            .ok()
            .map(std::rc::Rc::new);
        let native = |s: &str| {
            s.replace(
                "mod",
                if cfg!(target_os = "macos") {
                    "cmd"
                } else {
                    "ctrl"
                },
            )
            .replace('+', "-")
        };
        let mask = if input {
            "newline_in_message"
        } else {
            "ignore"
        };
        if let Ok(binding) = KeyBinding::load(
            &native(default),
            Box::new(Dispatch { id: mask.into() }),
            predicate.clone(),
            false,
            None,
            cx,
        ) {
            masks.push(binding);
        }
        let value = preferences
            .shortcuts
            .get(id)
            .map(String::as_str)
            .unwrap_or(default);
        if let Ok(binding) = KeyBinding::load(
            &native(value),
            Box::new(Dispatch { id: id.into() }),
            predicate,
            false,
            None,
            cx,
        ) {
            additions.push(binding);
        }
    }
    cx.clear_key_bindings();
    cx.bind_keys(retained);
    cx.bind_keys(masks);
    cx.bind_keys(additions);
    cx.refresh_windows();
}
impl Workspace {
    pub(crate) fn user_shortcut(
        &mut self,
        action: &Dispatch,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog_count > 0 {
            return;
        }
        match action.id.as_str() {
            "toggle_search" => self.search_dialog(w, cx),
            "toggle_sidebar" => self.toggle_sidebar(w, cx),
            "toggle_aux_panel" => self.toggle_aux(w, cx),
            "new_conversation" => self.begin_chat(w, cx),
            "open_folder" => self.choose_folder(w, cx),
            "open_settings" => self.settings(w, cx),
            "close_current_tab" => {
                if self.page_view.is_none() {
                    self.close_tab(self.tab_id(), w, cx);
                }
            }
            "close_all_file_tabs" => {
                if self.auxiliary_open {
                    if let Some(surface) = &self.auxiliary {
                        surface.read(cx).close_file_tabs(cx);
                    }
                }
                self.file_task = None;
                self.preview = None;
                cx.notify();
            }
            "next_tab" => self.cycle_tab(true, w, cx),
            "prev_tab" => self.cycle_tab(false, w, cx),
            _ => {}
        }
    }
}
