use gpui_kit::assets::IconName;
use gpui_kit::base::motion::Easing;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex, v_flex, ActiveTheme, Icon,
};
use gpui_kit::*;
use serde_json::Value;
use std::time::{Duration, Instant};

const HOVER: Duration = Duration::from_millis(150);
const BREAKPOINT: f32 = 640.;
const PULSE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
pub struct WelcomeSize {
    pub width: f32,
    pub height: f32,
}

impl WelcomeSize {
    pub fn columns(self) -> u16 {
        if self.width >= BREAKPOINT {
            3
        } else {
            2
        }
    }
    pub fn vh(self, percent: f32, low: f32, high: f32) -> f32 {
        (self.height * percent / 100.).clamp(low, high)
    }
    pub fn heading(self) -> f32 {
        (self.width.min(self.height) * 0.05).clamp(20., 36.)
    }
}

#[derive(Default)]
struct Hover {
    target: bool,
    from: f32,
    start: Option<Instant>,
}

impl Hover {
    fn sample(&self, immediate: bool) -> (f32, bool) {
        let target = if self.target { 1. } else { 0. };
        let Some(start) = self.start else {
            return (target, false);
        };
        let duration = HOVER.as_secs_f32() * (target - self.from).abs();
        let elapsed = start.elapsed().as_secs_f32();
        if immediate || elapsed >= duration {
            return (target, false);
        }
        let value = Easing::Ease.sample(elapsed / duration);
        (self.from + (target - self.from) * value, true)
    }

    fn set(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.target != hovered {
            self.from = self.sample(cx.reduce_motion()).0;
            self.target = hovered;
            self.start = Some(Instant::now());
            cx.notify();
        }
    }
}

pub fn scenario_icon(name: &Value) -> Icon {
    let glyph = match name.as_str().unwrap_or_default() {
        "barChart3" => IconName::ChartColumn,
        "briefcase" => IconName::BriefcaseBusiness,
        "chart" => IconName::ChartNoAxesCombined,
        "clipboard" => IconName::ClipboardList,
        "copyright" => IconName::Copyright,
        "fileText" => IconName::FileText,
        "fileSearch" => IconName::FileSearch,
        "flame" => IconName::Flame,
        "image" => IconName::Image,
        "megaphone" => IconName::Megaphone,
        "network" => IconName::Network,
        "package" => IconName::Package,
        "palette" => IconName::Palette,
        "penLine" => IconName::PenLine,
        "search" => IconName::Search,
        "shield" => IconName::ShieldCheck,
        "shoppingCart" => IconName::ShoppingCart,
        "users" => IconName::Users,
        "video" => IconName::Video,
        _ => IconName::Sparkles,
    };
    Icon::from(glyph).size(px(16.))
}

fn accent(tone: &Value) -> Rgba {
    rgb(match tone.as_str() {
        Some("purple") => 0xf0e7fb,
        Some("green") => 0xdef8eb,
        Some("amber") => 0xfff0e3,
        Some("rose") => 0xffe9ef,
        Some("slate") => 0xe7edf7,
        _ => 0xe8eefb,
    })
}

fn card_content(
    (item, image): (&Value, Option<std::sync::Arc<Image>>),
    size: WelcomeSize,
    cx: &App,
) -> Div {
    let icon = h_flex()
        .justify_center()
        .size(px(size.vh(5., 24., 36.)))
        .flex_shrink_0()
        .rounded_full()
        .bg(cx.theme().muted.opacity(0.45))
        .child(scenario_icon(&item["icon"]));
    let icon = if let Some(image) = image {
        img(image)
            .size(px(size.vh(5., 24., 36.)))
            .object_fit(ObjectFit::Contain)
            .into_any_element()
    } else {
        icon.into_any_element()
    };
    let header = h_flex().gap(px(size.vh(2., 8., 16.))).child(icon).child(
        div()
            .min_w_0()
            .line_height(relative(1.2))
            .font_weight(FontWeight::BOLD)
            .text_size(px(size.vh(2.3, 12., 15.)))
            .child(item["displayName"].as_str().unwrap_or_default().to_owned()),
    );
    let summary: Hsla = if cx.theme().is_dark() {
        cx.theme().muted_foreground
    } else {
        rgb(0x7c8192).into()
    };
    v_flex()
        .w_full()
        .h_full()
        .gap(px(size.vh(1., 4., 8.)))
        .child(header)
        .child(
            div()
                .text_color(summary)
                .text_size(px(size.vh(1.8, 10., 12.)))
                .line_height(relative(1.2))
                .line_clamp(2)
                .overflow_hidden()
                .child(item["summary"].as_str().unwrap_or_default().to_owned()),
        )
        .child(
            div()
                .mt_auto()
                .h(px(3.))
                .rounded_full()
                .bg(accent(&item["tone"])),
        )
}

pub fn card(
    (item, image): (&Value, Option<std::sync::Arc<Image>>),
    size: WelcomeSize,
    window: &mut Window,
    cx: &mut App,
) -> Button {
    let id = item["id"].as_str().unwrap_or_default();
    let hover = window.use_keyed_state(
        SharedString::from(format!("card-hover:{id}")),
        cx,
        |_, _| Hover::default(),
    );
    let (mix, moving) = hover
        .read(cx)
        .sample(cx.reduce_motion() || !window.is_visible());
    if moving {
        window.request_animation_frame();
    }
    let base: Hsla = if cx.theme().is_dark() {
        cx.theme().border
    } else {
        rgba(0xeceef3cc).into()
    };
    let border = base.blend(Hsla::from(rgb(0xdbe3ef)).opacity(mix));
    let shadow = BoxShadow::new(px(0.), px(2. + mix), black().opacity(0.04 + 0.02 * mix))
        .blur_radius(px(8. + 2. * mix));
    let background = cx.theme().background;
    Button::new(SharedString::from(format!("scenario:{id}")))
        .ghost()
        .accessibility_label(item["displayName"].as_str().unwrap_or_default().to_owned())
        .w_full()
        .h_auto()
        .min_h(px(size.vh(14., 80., 103.)))
        .p(px(size.vh(2., 8., 16.)))
        .rounded(px(16.))
        .bg(background)
        .border_1()
        .border_color(border)
        .shadow(vec![shadow])
        .child(card_content((item, image), size, cx))
        .on_hover(move |over, _, cx| hover.update(cx, |state, cx| state.set(*over, cx)))
}

pub fn loading(window: &Window, cx: &App) -> AnyElement {
    let placeholder = div()
        .w_full()
        .h(px(112.))
        .rounded_lg()
        .bg(cx.theme().muted.opacity(0.3));
    if !crate::control_motion::decorative_motion(window, cx) {
        return placeholder.into_any_element();
    }
    placeholder
        .with_animation(
            "scenario-loading",
            Animation::new(PULSE).repeat_synced().with_max_fps(crate::control_motion::text_rate(window, cx)),
            |view, phase| {
                let half = if phase < 0.5 {
                    phase * 2.
                } else {
                    2. * (1. - phase)
                };
                let t = Easing::CubicBezier {
                    x1: 0.4,
                    y1: 0.,
                    x2: 0.6,
                    y2: 1.,
                }
                .sample(half);
                view.opacity(1. - 0.5 * t)
            },
        )
        .into_any_element()
}
