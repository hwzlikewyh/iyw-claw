use crate::{
    appearance::Colors,
    dialog_controls::{text, Metrics},
    service::Service,
    workspace::Workspace,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        ActiveTheme,
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    *,
};
use std::time::Duration;

#[path = "settings_form.rs"]
mod form;
#[path = "settings_preferences.rs"]
pub(crate) mod preferences;
#[path = "settings_general.rs"]
mod general;
#[path = "settings_agents.rs"]
mod agents;
#[path = "settings_usage.rs"]
mod usage;
#[path = "settings_shortcuts.rs"]
pub(crate) mod shortcuts;
#[path="settings_system.rs"] mod system;
#[path="settings_skill_pack.rs"] mod skill_pack;
#[path="settings_event_feed.rs"] mod event_feed;
#[path="settings_computer.rs"] mod computer;
#[path="settings_skills.rs"] mod skills;
#[path="settings_memory.rs"] mod memory;
#[path="settings_channels.rs"] mod channels;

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
    main:AnyWindowHandle,
    api: Service,
    search: Entity<InputState>,
    section: Section,
    page_motion: crate::page_motion::PageMotion<&'static str>,
    drawer: bool,
    intelligent_ui: Option<bool>,
    intelligent_pending: bool,
    intelligent_error: Option<String>,
    font_inputs: [Entity<InputState>; 3],
    generation: u64,
    pane: Option<AnyView>,
    web: Option<Entity<gpui_webview::WebView>>,
    web_loading: bool,
    web_ready: bool,
    web_section: Option<&'static str>,
    web_view_id: String,
    error: Option<String>,
}

#[path = "settings_window.rs"]
mod window;
pub(crate) use window::SettingsWindow;

impl Settings {
    fn new(
        (workspace,main): (WeakEntity<Workspace>,AnyWindowHandle),
        api: Service,
        section: Section,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::appearance::Preferences::selected(cx).apply(w, cx);
        #[cfg(target_os="windows")]
        crate::desktop_brand::observe_scale(w,cx);
        #[cfg(target_os="windows")]
        if let Err(error)=crate::desktop_brand::apply(w,cx){eprintln!("设置品牌设置窗口图标失败：{error}");}
        let hint=||crate::native_language::label("SettingsShell",&["searchPlaceholder"]).unwrap_or("搜索设置...");
        let search = cx.new(|cx| InputState::new(w,cx).placeholder(hint()));
        cx.observe_global_in::<crate::native_language::LanguageChanged>(w,move|s,w,cx| {
            s.search.update(cx,|input,cx|input.set_placeholder(hint(),w,cx));
            w.set_window_title(crate::native_language::label("SettingsShell",&["title"]).unwrap_or("设置"));
            cx.notify();
        }).detach();
        cx.subscribe(&search, |_, _, e, cx| {
            if matches!(e, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let mut s = Self {
            workspace,
            main,
            api,
            search,
            section,
            page_motion: Default::default(),
            drawer: false,
            intelligent_ui: None,
            intelligent_pending: false,
            intelligent_error: None,
            font_inputs: Self::font_inputs(w, cx),
            generation: 0,
            pane: None,
            web: None,
            web_loading: false,
            web_ready: false,
            web_section: None,
            web_view_id: String::new(),
            error: None,
        };
        s.activate(section, w, cx);
        s
    }
    fn dismiss(&self, w: &mut Window, _cx: &mut App) {
        w.remove_window();
    }
    fn activate(&mut self, section: Section, w: &mut Window, cx: &mut Context<Self>) {
        if self.section.key == section.key && self.error.is_none()
            && (self.web_loading || self.web.is_some() || self.pane.is_some()
                || (section.key == "appearance" && (self.intelligent_pending || self.intelligent_ui.is_some()))) {
            self.drawer = false;
            self.sync_web_visibility(cx);
            cx.notify();
            return;
        }
        self.drawer = false;
        self.section = section;
        self.pane = None;
        self.error = None;
        if !self.web_section_active() {
            self.web = None;
            self.web_ready = false;
            self.web_loading = false;
            self.web_section = None;
            self.generation += 1;
        }
        if matches!(section.key, "general" | "agents" | "usage" | "shortcuts" | "system" | "skills" | "user-memory" | "chat-channels") {
            let (api, owner) = (self.api.clone(), self.workspace.clone());
            let page: AnyView = {
                if section.key == "chat-channels" { cx.new(|cx|channels::Channels::new((api,owner,self.main),w,cx)).into() }
                else if section.key == "user-memory" { cx.new(|cx|memory::Memory::new((api,owner,self.main),w,cx)).into() }
                else if section.key == "skills" { cx.new(|cx|skills::Skills::new(api,w,cx)).into() }
                else if section.key == "system" { cx.new(|cx|system::System::new((api,owner),w,cx)).into() }
                else if section.key == "shortcuts" { cx.new(shortcuts::Shortcuts::new).into() }
                else if section.key == "usage" { cx.new(|cx| usage::Usage::new(api, cx)).into() }
                else if section.key == "agents" { cx.new(|cx| agents::Agents::new(api, owner, w, cx)).into() }
                else { cx.new(|cx| general::General::new(api, owner, w, cx)).into() }
            };
            self.pane = Some(page);
        } else if section.key == "quick-messages" {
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
                runtime.update(cx, |state, cx| state.check(cx));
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
        self.sync_web_visibility(cx);
        cx.notify();
    }
    fn toggle_drawer(&mut self, cx: &mut Context<Self>) {
        self.drawer = !self.drawer;
        self.sync_web_visibility(cx);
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
                    .child(text(crate::native_language::label("SettingsShell",&["title"]).unwrap_or("设置"))),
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
        let animate = !self.web_section_active() && !cx.reduce_motion();
        let opacity = self.page_motion.sample(self.section.key, animate, w);
        let drawer = crate::page_motion::drawer(self.drawer, narrow, w, cx);
        let content = crate::page_motion::present(div().size_full().child(self.body(w, cx)), opacity);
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
                    .overflow_hidden()
                    .child(content),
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
            .when(narrow && drawer.should_render(), |v| {
                v.child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(black().opacity(0.75 * drawer.progress))
                        .when(self.drawer, |backdrop| backdrop.on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, _, _, cx| s.toggle_drawer(cx)),
                        )),
                )
                .child(
                    self.nav(true, cx)
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(-40. * (1. - drawer.progress)))
                        .opacity(drawer.progress)
                        .occlude(),
                )
            })
    }
}
