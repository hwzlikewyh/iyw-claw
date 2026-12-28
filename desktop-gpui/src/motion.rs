use crate::workspace::Workspace;
use gpui_kit::base::motion::Easing;
use gpui_kit::component::Theme;
use gpui_kit::*;
use std::time::{Duration, Instant};

const WIDTH_TIME: Duration = Duration::from_millis(180);
const LAYER_TIME: Duration = Duration::from_millis(150);

pub(crate) fn highlighted_text(
    text: SharedString,
    (base, shine): (Hsla, Hsla),
    intensity: impl Fn(f32) -> f32,
) -> StyledText {
    let count = text.chars().count() as f32;
    let highlights = text.char_indices().enumerate().filter_map(|(index, (start, ch))| {
        let light = intensity((index as f32 + 0.5) / count).clamp(0., 1.);
        (light > 0.).then(|| {
            let color = base.blend(shine.opacity(light));
            (start..start + ch.len_utf8(), HighlightStyle { color: Some(color), ..Default::default() })
        })
    });
    StyledText::new(text.clone()).with_highlights(highlights)
}
pub const EXPANDED_OFFSET: f32 = 4.0;
pub(crate) const DIALOG_TIME: Duration = Duration::from_millis(100);
pub(crate) const FORM_ENTRANCE: gpui_kit::component::dialog::DialogEntrance =
    gpui_kit::component::dialog::DialogEntrance::FadeSlide;
pub(crate) const CONVERSATION_TOOLS_RADIUS: f32 = 10.;
pub(crate) const ARTIFACT_RADIUS: f32 = 26.;
#[derive(Clone, Copy)]
pub enum DialogLayout {
    Standard,
    BotForm,
    BotTopic,
    MarketDetail,
    ScenarioCases,
    MarketInstall,
    SkillInventory,
    SessionDetails,
    WindowPicker,
    MemoryCorrection,
    Update,
    UpdateProgress,
    UpdateRequired,
    Knowledge,
    Project,
    ProjectReference,
    ConversationTools,
    Account,
    LoginGate,
    Logout,
    SpaceSwitch,
    Directory,
    Search,
    Artifact,
    ArtifactCollection,
    FileFullscreen,
    LibraryForm,
    LibraryUpload,
    LibraryPoints,
    Image,
    Manager,
}
impl DialogLayout {
    pub(crate) fn metrics(self, viewport: f32, rem: f32) -> (f32, f32) {
        let desired = match self {
            Self::ArtifactCollection => 72. * rem,
            Self::Update => 32. * rem,
            Self::UpdateRequired if viewport < 640. => 20. * rem,
            Self::UpdateProgress | Self::UpdateRequired => 28. * rem,
            Self::MarketDetail => 37.5 * rem,
            Self::MarketInstall => 36. * rem,
            Self::SkillInventory => 48. * rem,
            Self::WindowPicker => 64. * rem,
            Self::BotForm if viewport >= 640. => 32. * rem,
            Self::BotForm | Self::Standard => 28. * rem,
            _ => self.width(viewport),
        };
        let margin = if matches!(self, Self::FileFullscreen) { 0. } else { 32. };
        let width = desired.min((viewport - margin).max(0.));
        let radius = match self {
            Self::MarketDetail
            | Self::MarketInstall
            | Self::SkillInventory
            | Self::Project
            | Self::Knowledge
            | Self::Update
            | Self::Manager
            | Self::SessionDetails
            | Self::ProjectReference => 10.,
            Self::ConversationTools => CONVERSATION_TOOLS_RADIUS,
            Self::ScenarioCases => 20.,
            Self::Artifact | Self::ArtifactCollection => ARTIFACT_RADIUS,
            Self::MemoryCorrection | Self::LibraryForm | Self::LibraryUpload | Self::LibraryPoints => 10.,
            Self::FileFullscreen => 0.,
            Self::Image => 8.,
            Self::UpdateProgress
            | Self::Account
            | Self::LoginGate
            | Self::Logout
            | Self::SpaceSwitch
            | Self::Search => 18.,
            _ => 26.,
        };
        (width, radius)
    }

    pub fn width(self, viewport: f32) -> f32 {
        match self {
            Self::FileFullscreen => viewport,
            Self::MarketDetail => 600.,
            Self::ScenarioCases => 955.,
            Self::MarketInstall => 576.,
            Self::SkillInventory => 768.,
            Self::LibraryForm => 448.,
            Self::LibraryUpload => 672.,
            Self::LibraryPoints => 768.,
            Self::Image => (viewport * 0.92).min(1200.),
            Self::ProjectReference | Self::SessionDetails => 576.,
            Self::Knowledge => 864.,
            Self::ConversationTools | Self::ArtifactCollection => 1152.,
            Self::Artifact | Self::Manager | Self::WindowPicker => 1024.,
            Self::Logout | Self::SpaceSwitch | Self::BotTopic => 384.,
            Self::BotForm if viewport >= 640. => 512.,
            Self::BotForm => 448.,
            Self::UpdateRequired if viewport < 640. => 320.,
            Self::Standard | Self::Project | Self::UpdateProgress | Self::UpdateRequired => 448.,
            Self::Account | Self::LoginGate | Self::Update | Self::MemoryCorrection => 512.,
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
pub fn configure_dialogs(cx: &mut App) {
    let theme = Theme::global_mut(cx);
    theme.motion.duration_normal = DIALOG_TIME;
    theme.motion.easing_enter = Easing::Ease;
    theme.overlay = hsla(0., 0., 0., 0.8);
}

impl Workspace {
    pub(crate) fn show_web_layers(&self, visible: bool, cx: &mut App) {
        let visible = visible && self.home.drawer.is_none();
        if let Some(share) = &self.conversation_share {
            share.update(cx, |s, cx| s.sync_visibility(visible && self.page_view.is_none(), cx));
        }
        let visible = visible && !self.share_expanded(cx);
        if let Some(browser) = &self.browser {
            browser.update(cx, |browser, cx| browser.show_active(visible, cx));
        }
        if let Some(panel) = &self.auxiliary {
            panel.update(cx, |p, cx| p.set_visible(visible && self.auxiliary_open, cx));
        }
        if let Some(page) = self.page_view.as_ref().and_then(|(_, page)| page.web()) {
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
