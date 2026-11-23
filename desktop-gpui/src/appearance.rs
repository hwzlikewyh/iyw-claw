use crate::workspace::Workspace;
use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::{rgb, App, Context, Global, Hsla, Window, WindowAppearance};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
    #[default]
    System,
}
impl Global for Appearance {}
impl Appearance {
    fn file() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("iyw-claw-gpui-workspace").join("appearance.json"))
    }
    pub fn load() -> Self {
        Self::file()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn web_key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
    pub fn apply(self, w: &mut Window, cx: &mut App) {
        let dark = match self {
            Self::System => matches!(
                w.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
            Self::Dark => true,
            Self::Light => false,
        };
        Theme::change(
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            Some(w),
            cx,
        );
        Theme::global_mut(cx).font_family = "Inter".into();
        crate::motion::configure_dialogs(cx);
        cx.set_global(self);
    }
    pub fn selected(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
}
impl Workspace {
    pub fn apply_appearance(&mut self, mode: Appearance, w: &mut Window, cx: &mut Context<Self>) {
        mode.apply(w, cx);
        if let Some(path) = Appearance::file() {
            if let Ok(value) = serde_json::to_vec(&mode) {
                if let Err(error) = std::fs::write(path, value) {
                    self.status = format!("无法保存外观设置：{error}");
                }
            }
        }
        if let Some((_, panel)) = &self.page_view {
            let key = mode.web_key();
            let _=panel.read(cx).raw().evaluate_script(&format!("localStorage.setItem('theme','{key}');window.dispatchEvent(new StorageEvent('storage',{{key:'theme',newValue:'{key}'}}))"));
        }
        cx.notify();
    }
}
#[derive(Copy, Clone)]
pub struct Colors {
    pub dark: bool,
    pub background: Hsla,
    pub foreground: Hsla,
    pub panel: Hsla,
    pub sidebar: Hsla,
    pub muted: Hsla,
    pub muted_fg: Hsla,
    pub primary: Hsla,
    pub border: Hsla,
}
impl Colors {
    pub fn get(cx: &App) -> Self {
        let dark = cx.theme().is_dark();
        let tone = |light: u32, night: u32| Hsla::from(rgb(if dark { night } else { light }));
        Self {
            dark,
            background: tone(0xffffff, 0x09090b),
            foreground: tone(0x09090b, 0xfafafa),
            panel: tone(0xffffff, 0x18181b),
            sidebar: tone(0xfafafa, 0x18181b),
            muted: tone(0xf4f4f5, 0x27272a),
            muted_fg: tone(0x71717a, 0xa1a1aa),
            primary: tone(0x155dfc, 0x2b7fff),
            border: if dark {
                gpui_kit::white().opacity(0.1)
            } else {
                rgb(0xe4e4e7).into()
            },
        }
    }
    pub fn danger(self) -> Hsla {
        rgb(if self.dark { 0xff6467 } else { 0xe7000b }).into()
    }
    pub fn field(self) -> Hsla {
        if self.dark {
            self.background.blend(gpui_kit::white().opacity(0.045))
        } else {
            rgb(0xf7f7f7).into()
        }
    }
}
