use gpui_kit::base::{Button, DialogClose, DialogTitle};
use gpui_kit::component::{
    h_flex,
    input::{Input, InputState},
    v_flex, Icon, Theme,
};
use gpui_kit::*;
use std::borrow::Cow;

pub const CONTROL_RADIUS: f32 = 26.;
pub const SURFACE_PADDING: f32 = 24.;
pub const CONTROL_HEIGHT: f32 = 36.;
pub const FONT_SIZE: f32 = 14.;

thread_local! {
    static UI_FAMILY: std::cell::RefCell<SharedString> = std::cell::RefCell::new("Inter".into());
}
pub fn set_ui_font(name: &str) {
    UI_FAMILY.with(|family| *family.borrow_mut() = name.to_owned().into());
}

pub fn font() -> Font {
    Font {
        family: UI_FAMILY.with(|family| family.borrow().clone()),
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            #[cfg(windows)]
            "Microsoft YaHei UI".into(),
            "Noto Sans SC".into(),
        ])),
        ..Default::default()
    }
}

pub fn init(cx: &mut App) {
    cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
    if let Err(error) = cx
        .text_system()
        .add_fonts(vec![Cow::Borrowed(include_bytes!(
            "../assets/fonts/InterVariable.ttf"
        ))])
    {
        eprintln!("界面字体加载失败：{error}");
    }
    Theme::global_mut(cx).font_family = "Inter".into();
}

pub fn text(value: impl Into<SharedString>) -> StyledText {
    let value = value.into();
    if UI_FAMILY.with(|family| family.borrow().as_ref() != "Inter") {
        return StyledText::new(value);
    }
    #[cfg(windows)]
    let family: SharedString = "Microsoft YaHei UI".into();
    #[cfg(not(windows))]
    let family: SharedString = "Noto Sans SC".into();
    let ranges: Vec<_> = value
        .char_indices()
        .filter(|(_, ch)| matches!(*ch as u32, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef))
        .map(|(start, ch)| start..start + ch.len_utf8())
        .collect();
    StyledText::new(value)
        .with_highlights(
            ranges
                .iter()
                .cloned()
                .map(|r| (r, HighlightStyle::default())),
        )
        .with_font_family_overrides(ranges.into_iter().map(|r| (r, family.clone())))
}

pub struct Metrics(pub f32);

impl Metrics {
    pub fn dp(&self, value: f32) -> Pixels {
        px(value * self.0)
    }
    pub fn surface(&self, title: &'static str, hint: Option<&'static str>, _cx: &App) -> Div {
        let title = DialogTitle::new()
            .text_size(self.dp(18.))
            .line_height(self.dp(28.))
            .font_weight(FontWeight::MEDIUM)
            .child(div().relative().top(self.dp(-1.)).child(text(title)));
        let header = v_flex().pr(self.dp(40.)).gap(self.dp(6.)).child(title);
        let header = match hint {
            Some(hint) => header.child(
                div()
                    .text_size(self.dp(FONT_SIZE))
                    .line_height(self.dp(20.))
                    .text_color(rgb(0x737373))
                    .child(text(hint)),
            ),
            None => header,
        };
        v_flex()
            .relative()
            .p(self.dp(SURFACE_PADDING))
            .gap(self.dp(24.))
            .font(font())
            .text_size(self.dp(FONT_SIZE))
            .line_height(self.dp(20.))
            .text_color(rgb(0x0a0a0a))
            .child(header)
            .child(self.close())
    }

    pub fn close(&self) -> DialogClose {
        DialogClose::new()
            .absolute()
            .top(self.dp(16.))
            .right(self.dp(16.))
            .trigger(|button| {
                button
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(self.dp(32.))
                    .rounded(self.dp(CONTROL_RADIUS))
                    .hover(|s| s.bg(rgb(0xf5f5f5)).text_color(rgb(0xdc2626)))
                    .child(Icon::new(gpui_kit::component::IconName::Close).size(self.dp(16.)))
            })
    }

    pub fn button(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        primary: bool,
    ) -> Button {
        let label = label.into();
        let (background, foreground, border) = if primary {
            (rgb(0x171717), rgb(0xfafafa), rgba(0x00000000))
        } else {
            (rgb(0xf7f7f7), rgb(0x0a0a0a), rgb(0xe5e5e5))
        };
        Button::new(id)
            .accessibility_label(label.clone())
            .flex()
            .items_center()
            .justify_center()
            .h(self.dp(CONTROL_HEIGHT))
            .px(self.dp(12.))
            .gap(self.dp(6.))
            .rounded(self.dp(CONTROL_RADIUS))
            .border_1()
            .border_color(border)
            .bg(background)
            .text_color(foreground)
            .text_size(self.dp(FONT_SIZE))
            .line_height(self.dp(20.))
            .font_weight(FontWeight::MEDIUM)
            .hover(move |s| {
                s.bg(if primary {
                    rgb(0x454545)
                } else {
                    rgb(0xf2f2f2)
                })
            })
            .styles(|styles| styles.disabled(|s| s.opacity(0.5)))
            .child(text(label))
    }

    pub fn field(&self, state: &Entity<InputState>, name: &'static str, disabled: bool) -> Input {
        Styled::h(Input::new(state), self.dp(CONTROL_HEIGHT))
            .aria_label(name)
            .disabled(disabled)
            .rounded(self.dp(CONTROL_RADIUS))
            .bg(rgb(0xf7f7f7))
            .border_color(rgb(0xe5e5e5))
            .text_size(self.dp(FONT_SIZE))
            .line_height(self.dp(20.))
    }

    pub fn footer(&self, w: &Window) -> Div {
        if f32::from(w.viewport_size().width) >= 640. {
            h_flex().justify_end().gap(self.dp(8.))
        } else {
            v_flex().flex_col_reverse().items_stretch().gap(self.dp(8.))
        }
    }
}
