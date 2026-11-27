use crate::workspace::Workspace;
use gpui_kit::base::motion::Easing;
use gpui_kit::component::{
    dialog::{Dialog, DialogEntrance},
    Theme, WindowExt,
};
use gpui_kit::*;
use std::time::{Duration, Instant};
use std::{cell::Cell, rc::Rc};

const WIDTH_TIME: Duration = Duration::from_millis(180);
const LAYER_TIME: Duration = Duration::from_millis(150);
pub const EXPANDED_OFFSET: f32 = 4.0;
const DIALOG_TIME: Duration = Duration::from_millis(100);
#[derive(Clone, Copy)]
pub enum DialogLayout {
    Standard,
    Project,
    ProjectReference,
    ConversationTools,
    Account,
    LoginGate,
    Logout,
    Directory,
    Search,
    Artifact,
    Image,
    Manager,
}
impl DialogLayout {
    pub fn width(self, viewport: f32) -> f32 {
        match self {
            Self::Image => (viewport * 0.92).min(1200.),
            Self::ProjectReference => 576.,
            Self::ConversationTools => 1152.,
            Self::Artifact | Self::Manager => 1024.,
            Self::Logout => 384.,
            Self::Standard | Self::Project => 448.,
            Self::Account | Self::LoginGate => 512.,
            Self::Directory => {
                if viewport >= 640. {
                    512.
                } else {
                    448.
                }
            }
            Self::Search if viewport >= 1024. => 672.,
            Self::Search if viewport >= 768. => 576.,
            Self::Search => 512.,
        }
    }
}
const DIALOG_PADDING: f32 = 24.0;
const DIALOG_START_SCALE: f32 = 0.95;

struct DialogZoom {
    opened: Cell<Option<Instant>>,
    leaving: Cell<Option<(Instant, f32)>>,
}

impl DialogZoom {
    fn visibility(&self, now: Instant, leaving: bool) -> f32 {
        let opened = self.opened.get().unwrap_or_else(|| {
            self.opened.set(Some(now));
            now
        });
        let progress = |started: Instant| {
            Easing::Ease.sample(
                (now.duration_since(started).as_secs_f32() / DIALOG_TIME.as_secs_f32()).min(1.0),
            )
        };
        let entered = progress(opened);
        if leaving && self.leaving.get().is_none() {
            self.leaving.set(Some((now, entered)));
        }
        self.leaving
            .get()
            .map_or(entered, |(started, from)| from * (1.0 - progress(started)))
    }
}

pub fn configure_dialogs(cx: &mut App) {
    let theme = Theme::global_mut(cx);
    theme.motion.duration_normal = DIALOG_TIME;
    theme.motion.easing_enter = Easing::Ease;
    theme.overlay = hsla(0., 0., 0., 0.8);
}

impl Workspace {
    pub fn open_workspace_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static,
    ) {
        self.workspace_dialog(DialogLayout::Standard, window, cx, build);
    }

    pub fn workspace_dialog(
        &mut self,
        layout: DialogLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static,
    ) {
        let lifetime = cx.new(|_| ());
        let zoom = Rc::new(DialogZoom {
            opened: Cell::new(None),
            leaving: Cell::new(None),
        });
        self.dialog_count += 1;
        self.show_web_layers(false, cx);
        cx.observe_release(&lifetime, |this, _, cx| {
            this.dialog_count -= 1;
            if this.dialog_count == 0 {
                this.show_web_layers(true, cx);
            }
        })
        .detach();
        window.open_dialog(cx, move |dialog, window, cx| {
            let _lifetime = &lifetime;
            let t = if cx.reduce_motion() {
                1.0
            } else {
                zoom.visibility(Instant::now(), !window.has_active_dialog(cx))
            };
            let scale = DIALOG_START_SCALE + (1.0 - DIALOG_START_SCALE) * t;
            let viewport = f32::from(window.viewport_size().width);
            let width = layout.width(viewport).min((viewport - 32.).max(0.));
            let close = zoom.clone();
            let framed = matches!(layout, DialogLayout::Project | DialogLayout::Directory);
            let surface = dialog
                .centered()
                .entrance(DialogEntrance::Fade)
                .w(px(width * scale))
                .p(px(if framed { 0. } else { DIALOG_PADDING * scale }))
                .close_button(!framed)
                .border_0()
                .rounded(px(if matches!(layout, DialogLayout::Project) {
                    10.
                } else {
                    26.
                }))
                .on_close(move |_, _, _| {
                    close.visibility(Instant::now(), true);
                });
            build(surface, window, cx)
        });
    }

    pub(crate) fn show_web_layers(&self, visible: bool, cx: &mut App) {
        if let Some(browser) = &self.browser {
            browser.update(cx, |browser, cx| browser.show_active(visible, cx));
        }
        if let Some(panel) = &self.auxiliary {
            panel.update(cx, |p, cx| p.set_visible(visible, cx));
        }
        if let Some((_, page)) = &self.page_view {
            page.update(
                cx,
                |view, _| if visible { view.show() } else { view.hide() },
            );
        }
        if let Some(preview) = &self.preview {
            preview.visible(visible, cx);
        }
    }
}

#[derive(Clone, Copy)]
pub struct SidebarFrame {
    pub width: f32,
    pub expanded: f32,
    pub rail: f32,
}

impl SidebarFrame {
    fn endpoint(collapsed: bool) -> Self {
        let expanded = if collapsed { 0.0 } else { 1.0 };
        Self {
            width: expanded,
            expanded,
            rail: 1.0 - expanded,
        }
    }
}

pub struct SidebarTransition {
    started: Instant,
    from: SidebarFrame,
    to: SidebarFrame,
}

impl SidebarTransition {
    pub fn retarget(previous: Option<&Self>, collapsed: bool) -> Self {
        let started = Instant::now();
        let from = previous
            .map(|transition| transition.frame(started))
            .unwrap_or_else(|| SidebarFrame::endpoint(!collapsed));
        Self {
            started,
            from,
            to: SidebarFrame::endpoint(collapsed),
        }
    }

    fn frame(&self, now: Instant) -> SidebarFrame {
        let elapsed = now.duration_since(self.started);
        let panel = Easing::CubicBezier {
            x1: 0.2,
            y1: 0.0,
            x2: 0.0,
            y2: 1.0,
        };
        let expanded = Easing::CubicBezier {
            x1: 0.0,
            y1: 0.0,
            x2: 0.2,
            y2: 1.0,
        };
        let rail = Easing::CubicBezier {
            x1: 0.4,
            y1: 0.0,
            x2: 0.2,
            y2: 1.0,
        };
        let blend = |start: f32, end: f32, duration: Duration, curve: Easing| {
            let distance = (end - start).abs();
            if distance == 0.0 {
                return end;
            }
            let progress = (elapsed.as_secs_f32() / (duration.as_secs_f32() * distance)).min(1.0);
            if progress == 1.0 {
                return end;
            }
            start + (end - start) * curve.sample(progress)
        };
        SidebarFrame {
            width: blend(self.from.width, self.to.width, WIDTH_TIME, panel),
            expanded: blend(self.from.expanded, self.to.expanded, LAYER_TIME, expanded),
            rail: blend(self.from.rail, self.to.rail, LAYER_TIME, rail),
        }
    }

    pub fn sample(transition: &mut Option<Self>, collapsed: bool, animate: bool) -> SidebarFrame {
        if animate {
            if let Some(current) = transition.as_ref() {
                let frame = current.frame(Instant::now());
                if frame.width != current.to.width
                    || frame.expanded != current.to.expanded
                    || frame.rail != current.to.rail
                {
                    return frame;
                }
            }
        }
        *transition = None;
        SidebarFrame::endpoint(collapsed)
    }
}

pub fn sync_system_preference(_cx: &mut gpui_kit::App) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
        };
        let mut enabled = 1i32;
        let read = unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0)
        };
        if read != 0 {
            _cx.set_reduce_motion(enabled == 0);
        }
    }
}
