use crate::{
    appearance_palette::{Palette, PRESETS},
    workspace::Workspace,
};
use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::{px, rgb, App, Context, Global, Hsla, Window, WindowAppearance};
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
pub const ZOOM_LEVELS: [u16; 6] = [80, 90, 100, 110, 125, 150];

#[derive(Clone, Copy, Serialize)]
pub(crate) struct Preferences {
    pub mode: Appearance,
    pub color: &'static str,
    pub zoom: u16,
    pub sidebar: crate::sidebar_tree::ViewOptions,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: Appearance::System,
            color: "blue",
            zoom: 100,
            sidebar: Default::default(),
        }
    }
}

impl Global for Preferences {}

impl Preferences {
    pub fn selected(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    pub fn color_named(name: &str) -> Option<&'static str> {
        PRESETS.iter().copied().find(|preset| *preset == name)
    }

    pub fn load() -> Self {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum OnDisk {
            Legacy(Appearance),
            Current {
                mode: Appearance,
                color: String,
                zoom: u16,
                #[serde(default)]
                sidebar: crate::sidebar_tree::ViewOptions,
            },
        }
        let stored = Appearance::file()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| serde_json::from_slice::<OnDisk>(&bytes).ok());
        match stored {
            Some(OnDisk::Current {
                mode,
                color,
                zoom,
                sidebar,
            }) => Self {
                mode,
                sidebar,
                color: Self::color_named(&color).unwrap_or("blue"),
                zoom: if ZOOM_LEVELS.contains(&zoom) {
                    zoom
                } else {
                    100
                },
            },
            Some(OnDisk::Legacy(mode)) => Self {
                mode,
                ..Self::default()
            },
            None => Self::default(),
        }
    }

    pub fn web_script(self, notify: bool) -> String {
        let mode = self.mode.web_key();
        let color = self.color;
        let zoom = self.zoom;
        format!(
            r#"(() => {{
            for (const [key, newValue] of Object.entries({{
                "theme": "{mode}",
                "iyw-claw-theme-color": "{color}",
                "iyw-claw-zoom-level": "{zoom}"
            }})) {{
                if (localStorage.getItem(key) === newValue) continue;
                localStorage.setItem(key, newValue);
                if ({notify}) window.dispatchEvent(new StorageEvent("storage", {{key, newValue}}));
            }}
        }})()"#
        )
    }

    pub fn apply(self, w: &mut Window, cx: &mut App) {
        self.mode.apply(w, cx);
        cx.set_global(self);
        let dark = cx.theme().is_dark();
        let palette = Palette::get(self.color, dark);
        apply_palette(palette, cx);
        Theme::global_mut(cx).font_size = px(16. * f32::from(self.zoom) / 100.);
        self.apply_zoom(w);
        cx.refresh_windows();
    }

    pub fn apply_zoom(self, w: &mut Window) {
        w.set_rem_size(px(16. * f32::from(self.zoom) / 100.));
    }
}

fn apply_palette(palette: &Palette, cx: &mut App) {
    // 组件与 Base 层分别缓存颜色，统一写入才能让按钮、开关与应用配色一致。
    Theme::update(cx, |theme| {
    macro_rules! color {
        ($field:ident, $token:literal) => {
            theme.colors.$field = palette.token($token, theme.colors.$field);
        };
    }
    color!(background, "background");
    color!(foreground, "foreground");
    color!(popover, "popover");
    color!(popover_foreground, "popover-foreground");
    color!(primary, "primary");
    color!(primary_foreground, "primary-foreground");
    color!(muted, "muted");
    color!(muted_foreground, "muted-foreground");
    color!(secondary, "secondary");
    color!(secondary_foreground, "secondary-foreground");
    color!(accent, "accent");
    color!(accent_foreground, "accent-foreground");
    color!(border, "border");
    color!(input, "input");
    color!(ring, "ring");
    color!(sidebar, "sidebar");
    color!(sidebar_border, "sidebar-border");
    color!(sidebar_foreground, "sidebar-foreground");
    color!(sidebar_primary, "sidebar-primary");
    color!(sidebar_primary_foreground, "sidebar-primary-foreground");
    color!(sidebar_accent, "sidebar-accent");
    color!(sidebar_accent_foreground, "sidebar-accent-foreground");
    color!(danger, "destructive");
    theme.colors.button_primary = theme.colors.primary;
    theme.colors.button_primary_foreground = theme.colors.primary_foreground;
    theme.colors.button_primary_hover = theme
        .colors
        .background
        .blend(theme.colors.primary.opacity(0.85));
    theme.colors.button_primary_active = theme
        .colors
        .background
        .blend(theme.colors.primary.opacity(0.75));
    theme.colors.button_secondary = theme.colors.secondary;
    theme.colors.button_secondary_foreground = theme.colors.secondary_foreground;
    theme.colors.button_secondary_hover = theme.colors.background.blend(theme.colors.secondary.opacity(0.8));
    theme.colors.button_secondary_active = theme.colors.button_secondary_hover;
    theme.colors.switch = theme.colors.muted_foreground.opacity(0.3);
    theme.colors.switch_thumb = theme.colors.background;
    theme.colors.caret = theme.colors.foreground;
    theme.colors.selection = theme.colors.primary.opacity(0.25);
    });
}

impl Appearance {
    fn file() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("iyw-claw-gpui-workspace").join("appearance.json"))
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
        Theme::global_mut(cx).font_family = crate::display_preferences::Display::current(cx)
            .ui
            .family()
            .to_owned()
            .into();
        crate::motion::configure_dialogs(cx);
    }
    pub fn selected(cx: &App) -> Self {
        Preferences::selected(cx).mode
    }
}
impl Workspace {
    pub fn apply_appearance(&mut self, mode: Appearance, w: &mut Window, cx: &mut Context<Self>) {
        self.apply_preferences(
            Preferences {
                mode,
                ..Preferences::selected(cx)
            },
            w,
            cx,
        );
    }

    pub fn apply_preferences(
        &mut self,
        prefs: Preferences,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        prefs.apply(w, cx);
        self.tree.options = prefs.sidebar;
        self.rebuild_tree();
        self.history
            .layout
            .remeasure_items(0..self.history.len() + 2);
        if let Some(path) = Appearance::file() {
            let result = serde_json::to_vec(&prefs)
                .map_err(std::io::Error::other)
                .and_then(|data| {
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(path, data)
                });
            if let Err(error) = result {
                self.status = format!("无法保存外观设置：{error}");
            }
        }
        let script = format!(
            "{};{}",
            prefs.web_script(true),
            crate::display_preferences::Display::current(cx).web_script(prefs, true)
        );
        if let Some(panel) = self.page_view.as_ref().and_then(|(_, page)| page.web()) {
            let _ = panel.read(cx).raw().evaluate_script(&script);
        }
        if let Some(share) = &self.conversation_share {
            share.read(cx).sync_preferences(&script, cx);
        }
        if let Some(settings) = &self.settings_window {
            settings.sync_preferences(script, cx);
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
        let theme = cx.theme();
        let dark = theme.is_dark();
        let palette = Palette::get(Preferences::selected(cx).color, dark);
        Self {
            dark,
            background: theme.background,
            foreground: theme.foreground,
            panel: palette.token("card", theme.popover),
            sidebar: theme.sidebar,
            muted: theme.muted,
            muted_fg: theme.muted_foreground,
            primary: theme.primary,
            border: theme.border,
        }
    }
    pub fn danger(self) -> Hsla {
        gpui_kit::rgb(if self.dark { 0xff6467 } else { 0xe7000b }).into()
    }
    pub(crate) fn primary_text(self) -> Hsla {
        self.foreground.blend(self.primary.opacity(0.6))
    }
    pub fn field(self) -> Hsla {
        if self.dark {
            self.background.blend(gpui_kit::white().opacity(0.045))
        } else {
            rgb(0xf7f7f7).into()
        }
    }
}
