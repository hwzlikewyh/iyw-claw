use crate::appearance::Preferences;
use gpui_kit::{App, Global, SharedString, Window};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

pub const FAMILIES: [(&str, &str); 7] = [
    ("system-ui", "System UI"),
    ("system-mono", "System Monospace"),
    ("inter", "Inter"),
    ("geist", "Geist"),
    ("jetbrains-mono", "JetBrains Mono"),
    ("fira-code", "Fira Code"),
    ("geist-mono", "Geist Mono"),
];
pub const SIZES: [u8; 9] = [10, 11, 12, 13, 14, 15, 16, 18, 20];
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProcessMode {
    Minimal,
    #[default]
    Summary,
    Full,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResponseStyle {
    #[default]
    Concise,
    Standard,
    Detailed,
}
impl ResponseStyle {
    pub fn key(self) -> &'static str {
        match self {
            Self::Concise => "concise",
            Self::Standard => "standard",
            Self::Detailed => "detailed",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConversationDisplay {
    pub response_style: ResponseStyle,
    pub mode: ProcessMode,
    pub collapse_completed_turn: bool,
    pub auto_open_errors: bool,
}
impl Default for ConversationDisplay {
    fn default() -> Self {
        Self {
            response_style: Default::default(),
            mode: Default::default(),
            collapse_completed_turn: true,
            auto_open_errors: false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct FontChoice {
    pub id: String,
    pub custom: String,
    pub size: u8,
    pub ligatures: bool,
}
impl Default for FontChoice {
    fn default() -> Self {
        Self {
            id: "system-mono".into(),
            custom: String::new(),
            size: 13,
            ligatures: false,
        }
    }
}
impl FontChoice {
    pub fn label(&self) -> &str {
        FAMILIES
            .iter()
            .find(|(id, _)| *id == self.id)
            .map(|(_, name)| *name)
            .unwrap_or("自定义…")
    }
    pub fn family(&self) -> &str {
        match self.id.as_str() {
            "system-ui" => ".SystemUIFont",
            "system-mono" => "Consolas",
            "custom" if !self.custom.trim().is_empty() => self.custom.trim(),
            "custom" => ".SystemUIFont",
            "fira-code" => "Fira Code Light",
            _ => self.label(),
        }
    }
    pub fn supports_ligatures(&self) -> bool {
        matches!(self.id.as_str(), "jetbrains-mono" | "fira-code" | "custom")
    }
    fn stack(&self) -> String {
        let mono = matches!(
            self.id.as_str(),
            "system-mono" | "jetbrains-mono" | "fira-code" | "geist-mono"
        );
        let base = if mono {
            "ui-monospace, Consolas, monospace"
        } else {
            "system-ui, sans-serif"
        };
        match self.id.as_str() {
            "system-ui" | "system-mono" => base.into(),
            "custom" => format!("\"{}\", {base}", self.custom),
            _ => format!("\"{} Variable\", {base}", self.label()),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Display {
    pub conversation: ConversationDisplay,
    #[serde(default = "interface_font")]
    pub ui: FontChoice,
    pub editor: FontChoice,
    pub terminal: FontChoice,
    pub wrap: bool,
    pub hide_browser: bool,
}
fn interface_font() -> FontChoice {
    FontChoice {
        id: "inter".into(),
        ..Default::default()
    }
}
impl Global for Display {}
#[derive(Default)]
struct LoadedFonts(HashSet<String>);
impl Global for LoadedFonts {}
impl Display {
    pub(crate) fn browser_hidden(cx: &App) -> bool {
        cx.try_global::<Self>()
            .is_some_and(|display| display.hide_browser)
    }
    fn file() -> Option<PathBuf> {
        Some(
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                .join("iyw-claw-gpui-workspace/display.json"),
        )
    }
    pub fn current(cx: &App) -> Self {
        cx.try_global::<Self>().cloned().unwrap_or_else(|| Self {
            ui: interface_font(),
            ..Default::default()
        })
    }
    pub fn process(cx: &App) -> ConversationDisplay {
        cx.try_global::<Self>()
            .map(|display| display.conversation)
            .unwrap_or_default()
    }
    pub fn load(cx: &mut App) {
        let value = Self::file()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_else(|| Self {
                ui: interface_font(),
                ..Default::default()
            });
        cx.set_global(LoadedFonts::default());
        value.apply(cx);
    }
    pub fn apply(&self, cx: &mut App) {
        for font in [&self.ui, &self.editor, &self.terminal] {
            if cx.global::<LoadedFonts>().0.contains(&font.id) {
                continue;
            }
            let bytes: &'static [u8] = match font.id.as_str() {
                "geist" => include_bytes!("../assets/fonts/geist.ttf"),
                "geist-mono" => include_bytes!("../assets/fonts/geist-mono.ttf"),
                "jetbrains-mono" => include_bytes!("../assets/fonts/jetbrains-mono.ttf"),
                "fira-code" => include_bytes!("../assets/fonts/fira-code.ttf"),
                _ => continue,
            };
            if cx
                .text_system()
                .add_fonts(vec![Cow::Borrowed(bytes)])
                .is_ok()
            {
                cx.global_mut::<LoadedFonts>().0.insert(font.id.clone());
            }
        }
        gpui_kit::component::Theme::global_mut(cx).font_family =
            SharedString::from(self.ui.family().to_owned());
        crate::dialog_controls::set_ui_font(self.ui.family());
        cx.set_global(self.clone());
    }
    pub fn persist(&self) -> Result<(), String> {
        let path = Self::file().ok_or("无法获取外观配置目录")?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let value = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        std::fs::write(path, value).map_err(|e| e.to_string())
    }
    pub fn web_script(&self, prefs: Preferences, notify: bool) -> String {
        let mut keys: BTreeMap<String, String> = BTreeMap::new();
        keys.insert(
            "workspace:browser-visible".into(),
            (!self.hide_browser).to_string(),
        );
        for (scope, font) in [
            ("ui", &self.ui),
            ("editor", &self.editor),
            ("terminal", &self.terminal),
        ] {
            keys.insert(format!("iyw-claw-{scope}-font"), font.id.clone());
            keys.insert(format!("iyw-claw-{scope}-font-custom"), font.custom.clone());
            if scope != "ui" {
                keys.insert(format!("iyw-claw-{scope}-font-size"), font.size.to_string());
                keys.insert(
                    format!("iyw-claw-{scope}-ligatures"),
                    u8::from(font.ligatures).to_string(),
                );
            }
        }
        keys.insert("iyw-claw-ui-font-stack".into(), self.ui.stack());
        keys.insert(
            "iyw-claw-editor-word-wrap".into(),
            u8::from(self.wrap).to_string(),
        );
        keys.insert(
            "iyw-claw-conversation-display-preferences".into(),
            json!(self.conversation).to_string(),
        );
        keys.insert(
            "workspace:sidebar-show-completed".into(),
            prefs.sidebar.show_completed.to_string(),
        );
        keys.insert(
            "workspace:sidebar-section-order".into(),
            if prefs.sidebar.chats_first {
                "chats-first"
            } else {
                "folders-first"
            }
            .into(),
        );
        keys.insert(
            "workspace:sidebar-sort-mode".into(),
            if prefs.sidebar.created_first {
                "created"
            } else {
                "updated"
            }
            .into(),
        );
        let values: Value = json!(keys);
        format!("(()=>{{for(const [key,newValue] of Object.entries({values})){{if(localStorage.getItem(key)===newValue)continue;localStorage.setItem(key,newValue);if({notify})window.dispatchEvent(new StorageEvent('storage',{{key,newValue}}));}}}})()")
    }
}
impl crate::workspace::Workspace {
    pub fn update_display(
        &mut self,
        display: Display,
        w: &mut Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        if let Err(error) = display.persist() {
            self.status = format!("无法保存显示设置：{error}");
        }
        display.apply(cx);
        self.history
            .layout
            .remeasure_items(0..self.history.len() + 2);
        let script = display.web_script(Preferences::selected(cx), true);
        if let Some(web) = self.page_view.as_ref().and_then(|(_, page)| page.web()) {
            let _ = web.read(cx).raw().evaluate_script(&script);
        }
        w.refresh();
        cx.refresh_windows();
        cx.notify();
    }
}
