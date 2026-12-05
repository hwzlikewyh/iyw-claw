use crate::{
    appearance::Colors,
    dialog_controls::{text, Metrics},
    service::Service,
    workspace::Workspace,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    *,
};
use std::time::Duration;

#[path = "appearance_controls.rs"]
mod appearance_controls;
#[path = "settings_appearance.rs"]
mod appearance_page;
#[path = "settings_content.rs"]
mod content;
#[path = "settings_display.rs"]
mod display;
#[path = "settings_fonts.rs"]
mod fonts;
#[path = "settings_navigation.rs"]
mod navigation;
#[path = "settings_performance.rs"]
mod performance;
#[path = "settings_sidebar_view.rs"]
mod sidebar_view;
use navigation::Section;
#[path = "quick_messages.rs"]
pub(crate) mod quick_messages;
gpui_kit::actions!(settings_shortcut, [OpenSettings]);
#[path = "runtime_environment.rs"]
mod runtime;
pub(crate) use runtime::RuntimeEnvironment;

struct Settings {
    workspace: WeakEntity<Workspace>,
    api: Service,
    search: Entity<InputState>,
    section: Section,
    drawer: bool,
    intelligent_ui: Option<bool>,
    intelligent_pending: bool,
    intelligent_error: Option<String>,
    font_inputs: [Entity<InputState>; 3],
    generation: u64,
    pane: Option<AnyView>,
    web: Option<Entity<gpui_webview::WebView>>,
    error: Option<String>,
}

#[path = "settings_window.rs"]
mod window;
pub(crate) use window::SettingsWindow;

impl Settings {
    fn new(
        workspace: WeakEntity<Workspace>,
        api: Service,
        section: Section,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(target_os="windows")]
        if let Err(error)=crate::desktop_brand::apply(w,cx){eprintln!("设置品牌设置窗口图标失败：{error}");}
        let search = cx.new(|cx| InputState::new(w, cx).placeholder("搜索设置..."));
        cx.subscribe(&search, |_, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let mut s = Self {
            workspace,
            api,
            search,
            section,
            drawer: false,
            intelligent_ui: None,
            intelligent_pending: false,
            intelligent_error: None,
            font_inputs: Self::font_inputs(w, cx),
            generation: 0,
            pane: None,
            web: None,
            error: None,
        };
        s.activate(section, w, cx);
        s
    }
    fn dismiss(&self, w: &mut Window, _cx: &mut App) {
        w.remove_window();
    }
    fn activate(&mut self, section: Section, w: &mut Window, cx: &mut Context<Self>) {
        self.drawer = false;
        self.section = section;
        self.generation += 1;
        self.pane = None;
        self.web = None;
        self.error = None;
        if section.key == "quick-messages" {
            let api = self.api.clone();
            self.pane = Some(
                cx.new(|cx| quick_messages::QuickMessages::new(api, w, cx))
                    .into(),
            );
        } else if section.key == "runtime-environment" {
            let _ = self.workspace.update(cx, |owner, cx| {
                let api = self.api.clone();
                let runtime = owner
                    .runtime_settings
                    .get_or_insert_with(|| cx.new(|_| RuntimeEnvironment::new(api)));
                self.pane = Some(runtime.clone().into());
            });
        } else if section.key == "performance" {
            let api = self.api.clone();
            self.pane = Some(
                cx.new(|cx| performance::Performance::new(api, w, cx))
                    .into(),
            );
        } else if section.key == "appearance" {
            self.refresh_intelligent_ui(None, cx);
        } else {
            self.open_body(w, cx);
        }
        cx.notify();
    }
    fn toggle_drawer(&mut self, cx: &mut Context<Self>) {
        self.drawer = !self.drawer;
        if let Some(web) = &self.web {
            web.update(cx, |v, _| if self.drawer { v.hide() } else { v.show() });
        }
        cx.notify();
    }
    fn body(&self, w: &Window, cx: &Context<Self>) -> AnyElement {
        if self.section.key == "appearance" {
            return self.appearance_page(w, cx);
        }
        if let Some(content) = &self.pane {
            return content.clone().into_any_element();
        }
        if let Some(web) = &self.web {
            return web.clone().into_any_element();
        }
        let mut status = v_flex()
            .size_full()
            .justify_center()
            .items_center()
            .gap_3()
            .text_sm();
        if let Some(error) = &self.error {
            status = status.child(text(error.clone())).child(
                Metrics(1.)
                    .button("settings-retry", "重试", false)
                    .on_click(cx.listener(|s, _, w, cx| s.activate(s.section, w, cx))),
            );
        } else {
            status = status.child(text("加载中…"));
        }
        status.into_any_element()
    }
}
impl Render for Settings {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::appearance::Preferences::selected(cx).apply_zoom(w);
        let c = Colors::get(cx);
        let narrow = f32::from(w.viewport_size().width) < 768.;
        if !narrow && self.drawer {
            self.toggle_drawer(cx);
        }
        let head = h_flex()
            .relative()
            .h(px(if narrow { 44. } else { 32. }))
            .w_full()
            .flex_shrink_0()
            .justify_center()
            .bg(c.background.blend(c.muted.opacity(0.7)))
            .border_b_1()
            .border_color(c.border)
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_sm()
                    .child(text("设置")),
            )
            .when(narrow, |h| {
                h.child(
                    gpui_kit::base::Button::new("settings-menu")
                        .accessibility_label("设置菜单")
                        .absolute()
                        .left(px(12.))
                        .size(px(32.))
                        .flex()
                        .justify_center()
                        .items_center()
                        .child(navigation::glyph("Menu", 16.))
                        .on_click(cx.listener(|s, _, _, cx| s.toggle_drawer(cx))),
                )
            });
        let main = h_flex()
            .flex_1()
            .w_full()
            .min_h_0()
            .when(!narrow, |v| v.child(self.nav(false, cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .h_full()
                    .child(self.body(w, cx)),
            );
        v_flex()
            .relative()
            .size_full()
            .bg(c.background)
            .text_color(c.foreground)
            .overflow_hidden()
            .font(crate::dialog_controls::font())
            .child(
                gpui_kit::component::TitleBar::new()
                    .h(px(if narrow { 44. } else { 32. }))
                    .child(head),
            )
            .child(main)
            .when(narrow && self.drawer, |v| {
                v.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(black().opacity(0.75))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, _, cx| s.toggle_drawer(cx)),
                        ),
                )
                .child(
                    self.nav(true, cx)
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .occlude(),
                )
            })
    }
}
