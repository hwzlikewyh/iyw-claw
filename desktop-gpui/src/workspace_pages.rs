use crate::workspace::Workspace;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use gpui_webview::WebView;
#[path="artwork_preview.rs"] pub(crate) mod artwork;

#[path = "market_catalog.rs"]
mod market;

pub(crate) enum Page {
    Bot(Option<i32>),
    Native(AnyView),
    MarketChild { catalog: AnyView, content: Box<Page> },
    Opening(String),
    Failed { path: String, error: String },
    Web(String, Entity<WebView>),
}
impl Page {
    pub(crate) fn web(&self) -> Option<&Entity<WebView>> {
        match self { Self::Web(_, web) => Some(web), Self::MarketChild { content, .. } => content.web(), _ => None }
    }
    fn is_current(&self, path: &str, title: &str) -> bool {
        match self {
            Self::MarketChild { content, .. } => content.is_current(path, title),
            Self::Opening(route) | Self::Web(route, _) => route == path,
            Self::Native(_) => TOOLS.contains(&(title, path)),
            Self::Failed { .. } | Self::Bot(_) => false,
        }
    }
}


const TOOLS: &[(&str, &str)] = &[
    ("定时任务", "/workspace/panel?section=automations"),
    ("能力市场", "/native-market"),
    ("资源区", "/workspace/panel?section=resources"),
    ("知识库", "library"),
];

impl Workspace {
    pub fn navigation(&self, rail: bool, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::appearance::Colors::get(cx);
        use crate::{dialog_controls::text, sidebar_controls as controls};
        let mut menu = v_flex()
            .flex_shrink_0()
            .border_b_1()
            .border_color(colors.border.opacity(0.6));
        menu = if rail {
            menu.py(px(8.)).items_center()
        } else {
            menu.px(px(8.)).pb(px(12.))
        };
        if !rail {
            let glyph = controls::fold_arrow(("workbench-arrow".into(), self.home.folded), w, cx);
            menu = menu.child(
                gpui_kit::base::Button::new("workbench-group")
                    .accessibility_label("工作台")
                    .aria_expanded(!self.home.folded)
                    .tab_stop(self.home.drawer.is_some() || !self.home.collapsed)
                    .focus_visible(move |v| v.bg(colors.muted).text_color(colors.foreground))
                    .flex()
                    .items_center()
                    .justify_start()
                    .w_full()
                    .h(px(32.))
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(px(8.))
                    .text_size(px(12.))
                    .text_color(colors.muted_fg)
                    .child(glyph)
                    .child(text("工作台"))
                    .hover(move |s| s.bg(colors.muted))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.home.folded = !s.home.folded;
                        cx.notify();
                    })),
            );
        }
        if rail || !self.home.folded {
            let mut entries = v_flex().gap(px(if rail { 6. } else { 2. }));
            for (index, (&(label, path), data)) in
                TOOLS.iter().zip(crate::chrome::TOOL_ICONS).enumerate()
            {
                let active = self
                    .page_view
                    .as_ref()
                    .is_some_and(|(name, _)| name == label);
                let unseen=label=="定时任务" && self.home.automation_badge>0;
                let glyph = controls::icon(data, 14.).text_color(if active {
                    colors.primary
                } else {
                    colors.muted_fg
                });
                let action = colors
                        .nav(("tool", index), label, (glyph, rail, false))
                        .selected(active)
                        .tab_stop(self.home.drawer.is_some() || rail == self.home.collapsed)
                        .when(active, |s| {
                            s.bg(colors.primary.opacity(0.08)).when(!rail, |s| {
                                s.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top(px(8.))
                                        .bottom(px(8.))
                                        .w(px(2.))
                                        .bg(colors.primary),
                                )
                            })
                        })
                        .when(unseen,|v|{
                            let count=self.home.automation_badge;
                            let color=colors.danger();
                            let badge=if rail {div().absolute().top_1().right_1().size(px(6.)).rounded_full().bg(color)}
                                else{div().ml_auto().rounded(px(4.)).px_1p5().text_size(px(10.))
                                    .bg(color.opacity(0.1)).text_color(color).child(count.to_string())};
                            v.accessibility_label(format!("{label}，{count} 个未读失败")).child(badge)
                        })
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.close_sidebar_drawer(w, cx);
                            s.open_page(label, path, w, cx);
                        }));
                let tint = |amount| colors.sidebar.blend(colors.primary.opacity(amount));
                let (idle, over) = if active { (tint(0.08), tint(0.12)) } else { (colors.sidebar, colors.muted) };
                entries = entries.child(crate::control_motion::tint(action, idle, over));
            }
            if rail { entries = entries.child(self.bot_rail(cx)); }
            menu = menu.child(entries);
        }
        menu
    }

    pub fn open_page(
        &mut self,
        title: &str,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page_view.as_ref().is_some_and(|(name, page)| name == title && page.is_current(path, title)) {
            return;
        }
        if path == "/native-market" && self.return_market(cx) { return; }
        if let Some(section) = market::index_section(path) {
            self.open_market(section, window, cx);
            return;
        }
        if path == "/workspace/panel?section=resources" {
            self.open_resources(window,cx);
            return;
        }
        if path == "library" {
            self.open_library(window, cx);
            return;
        }
        if path == "/workspace/panel?section=automations" {
            self.open_automations(window, cx);
            return;
        }
        let Some(api) = self.api.as_ref() else { return };
        self.file_task.take();
        self.preview.take();
        let url = format!("{}{path}", api.origin);
        self.page_request.take();
        let builder = match api.panel_builder(&url, cx) {
            Ok(builder) => builder,
            Err(error) => {
                self.page_view = Some((title.into(), self.market_child(path, Page::Failed { path: path.into(), error })));
                cx.notify();
                return;
            }
        };
        let marker = cx.new(|_| ());
        let pending = marker.downgrade();
        self.page_request = Some(marker);
        let owner = cx.weak_entity();
        self.page_view = Some((title.into(), self.market_child(path, Page::Opening(path.into()))));
        let path = path.to_owned();
        let title = title.to_owned();
        let ready = move |result: Result<WebView, String>, _: &mut Window, cx: &mut App| {
            if pending.upgrade().is_none() {
                return;
            }
            let _ = owner.update(cx, |this, cx| {
                this.page_request.take();
                match result {
                    Ok(mut view) => {
                        if this.dialog_count > 0 {
                            view.hide();
                        }
                        let panel = Page::Web(path.clone(), cx.new(|_| view));
                        this.page_view = Some((title, this.market_child(&path, panel)));
                        this.status.clear();
                    }
                    Err(error) => {
                        let panel = Page::Failed { path: path.clone(), error };
                        this.page_view = Some((title, this.market_child(&path, panel)));
                    }
                }
                cx.notify();
            });
        };
        crate::web_mount::mount(builder, window, cx, ready);
        cx.notify();
    }

    pub fn web_panel(
        &self,
        title: &str,
        panel: &Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex_1()
            .h_full()
            .min_w_0()
            .min_h_0()
            .child(match panel {
                Page::Bot(Some(topic)) => self.bot_topic(*topic, window, cx),
                Page::Bot(None) => self.bot_empty(cx),
                Page::Native(view) => view.clone().into_any_element(),
                Page::MarketChild { content, .. } => self.market_child_view(content, window, cx).into_any_element(),
                Page::Web(_, view) => view.clone().into_any_element(),
                Page::Opening(_) => v_flex().size_full().items_center().justify_center()
                    .child(format!("正在打开{title}…")).into_any_element(),
                Page::Failed { path, error } => {
                    let (title, path) = (title.to_owned(), path.clone());
                    v_flex().size_full().items_center().justify_center().gap_2()
                        .child(format!("打开{title}失败：{error}"))
                        .child(gpui_kit::component::button::Button::new("retry-workbench-page")
                            .label("重试").on_click(cx.listener(move |s, _, w, cx| s.open_page(&title, &path, w, cx))))
                        .into_any_element()
                }
            })
    }
}

impl crate::service::Service {
    pub(crate) fn panel_builder(
        &self,
        url: &str,
        cx: &App,
    ) -> Result<wry::WebViewBuilder<'static>, String> {
        let origin = self.origin.clone();
        let script = self.web_login()?;
        let preferences = crate::appearance::Preferences::selected(cx);
        let appearance = format!(
            "{};{};{}",
            preferences.web_script(false),
            crate::display_preferences::Display::current(cx).web_script(preferences, false),
            crate::workspace_settings::preferences::Preferences::current(cx).web_script()
        );
        let theme_origin = serde_json::to_string(&origin).expect("loopback origin");
        let script = format!(
            "{script} if(window===window.top && location.origin==={theme_origin}){{{appearance};}}"
        );
        Ok(wry::WebViewBuilder::new()
            .with_url(url)
            .with_incognito(true)
            .with_devtools(false)
            .with_initialization_script_for_main_only(script, true)
            .with_navigation_handler(move |url| {
                url.strip_prefix(&origin)
                    .is_some_and(|path| path.starts_with('/'))
            })
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny))
    }
}
