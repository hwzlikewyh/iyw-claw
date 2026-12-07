use crate::{service::Service, workspace::Workspace};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        v_flex,
    },
    *,
};
use gpui_webview::WebView;
use serde::Deserialize;
use std::collections::HashSet;

#[path = "conversation_share_workspace.rs"]
mod integration;
const MAX_IPC_BYTES: usize = 4 * 1024 * 1024;
const FOOTER_FRACTION: f32 = 0.4;

#[derive(Deserialize)]
struct Event {
    view: String,
    action: String,
    selected: Option<HashSet<String>>,
    available: Option<HashSet<String>>,
    busy: Option<bool>,
    result: Option<bool>,
    expanded: Option<bool>,
    height: Option<f32>,
}
#[derive(Default, PartialEq)]
struct Selection {
    selected: HashSet<String>,
    available: HashSet<String>,
    busy: bool,
    result: bool,
}
pub(crate) struct Share {
    owner: WeakEntity<Workspace>,
    id: String,
    web: Option<Entity<WebView>>,
    error: Option<String>,
    selection: Selection,
    toolbar_busy: bool,
    expanded: bool,
    visible: bool,
    height: f32,
    maximum: Option<f32>,
    external: Option<Task<()>>,
}
impl Share {
    fn new(owner: WeakEntity<Workspace>) -> Self {
        Self {
            owner,
            id: uuid::Uuid::new_v4().to_string(),
            web: None,
            error: None,
            selection: Selection::default(),
            toolbar_busy: false,
            expanded: false,
            visible: true,
            height: 200.,
            maximum: None,
            external: None,
        }
    }
    fn load(&mut self, input: (Service, i32, String), w: &Window, cx: &mut Context<Self>) {
        let (api, conversation, agent) = input;
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query
            .append_pair("section", "conversation-share")
            .append_pair("conversation", &conversation.to_string())
            .append_pair("agent", &agent)
            .append_pair("view", &self.id);
        let url = format!("{}/workspace/panel?{}", api.origin, query.finish());
        let builder = match api.panel_builder(&url, cx) {
            Ok(builder) => builder,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        let builder = self.ipc(builder, api.origin, w, cx);
        let builder = self.external_links(builder, w, cx);
        let target = cx.weak_entity();
        crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
            let _ = target.update(cx, |s, cx| {
                match result {
                    Ok(mut web) => {
                        if !s.visible {
                            web.hide();
                        }
                        s.web = Some(cx.new(|_| web));
                    }
                    Err(error) => {
                        eprintln!("加载会话分享面板失败：{error}");
                        s.error = Some(error);
                    }
                }
                cx.notify();
            });
        });
    }
    fn external_links(
        &mut self,
        builder: wry::WebViewBuilder<'static>,
        w: &Window,
        cx: &App,
    ) -> wry::WebViewBuilder<'static> {
        let (sender, receiver) = async_channel::bounded::<String>(8);
        self.external = Some(w.spawn(cx, async move |cx| {
            while let Ok(url) = receiver.recv().await {
                if cx.update(|_, cx| cx.open_url(&url)).is_err() {
                    break;
                }
            }
        }));
        builder
            .with_clipboard(true)
            .with_new_window_req_handler(move |url, _| {
                if url::Url::parse(&url).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
                    let _ = sender.try_send(url);
                }
                wry::NewWindowResponse::Deny
            })
    }
    fn ipc(
        &self,
        builder: wry::WebViewBuilder<'static>,
        origin: String,
        w: &Window,
        cx: &Context<Self>,
    ) -> wry::WebViewBuilder<'static> {
        let (owner, origin, key, context) =
            (cx.weak_entity(), origin, self.id.clone(), w.to_async(cx));
        builder
            .with_transparent(true)
            .with_ipc_handler(move |request| {
                if request.body().len() > MAX_IPC_BYTES
                    || url::Url::parse(&request.uri().to_string())
                        .ok()
                        .is_none_or(|url| url.origin().ascii_serialization() != origin)
                {
                    return;
                }
                let Ok(event) = serde_json::from_str::<Event>(request.body()) else {
                    return;
                };
                if event.view != key {
                    return;
                }
                let owner = owner.clone();
                context
                    .spawn(async move |cx| {
                        let _ = owner.update_in(cx, |s, _, cx| s.event(event, cx));
                    })
                    .detach();
            })
    }
    fn event(&mut self, event: Event, cx: &mut Context<Self>) {
        if event.action == "ready" {
            self.maximum = None;
            cx.notify();
            return;
        }
        if event.action == "close" {
            let owner = self.owner.clone();
            let current = cx.entity_id();
            // IPC 正在借用 Share，延后移除，避免 Workspace 回读同一实体导致闪退。
            cx.defer(move |cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.conversation_share
                        .as_ref()
                        .is_some_and(|v| v.entity_id() == current)
                    {
                        s.close_conversation_share(cx);
                    }
                });
            });
            return;
        }
        let changed = self.update_state(event);
        if !changed {
            return;
        }
        let owner = self.owner.clone();
        cx.defer(move |cx| {
            let _ = owner.update(cx, |s, cx| {
                s.history.layout.remeasure_items(0..s.history.len() + 2);
                s.show_web_layers(s.dialog_count == 0, cx);
                cx.notify();
            });
        });
        cx.notify();
    }
    fn update_state(&mut self, event: Event) -> bool {
        if event.action == "selection" {
            let next = Selection {
                selected: event.selected.unwrap_or_default(),
                available: event.available.unwrap_or_default(),
                busy: event.busy.unwrap_or(false),
                result: event.result.unwrap_or(false),
            };
            let changed = self.selection != next;
            self.selection = next;
            changed
        } else if event.action == "layout" {
            let expanded = event.expanded.unwrap_or(false);
            let height = event
                .height
                .filter(|n| n.is_finite())
                .unwrap_or(self.height)
                .max(1.);
            let busy = event.busy.unwrap_or(false);
            let changed = self.expanded != expanded
                || (self.height - height).abs() > 0.5
                || self.toolbar_busy != busy;
            self.expanded = expanded;
            self.height = height;
            self.toolbar_busy = busy;
            changed
        } else {
            false
        }
    }
    fn toggle(&self, ids: &[String], checked: bool, cx: &App) {
        if self.busy() || self.selection.result {
            return;
        }
        if let Some(web) = &self.web {
            let detail = serde_json::json!({"view": self.id, "ids": ids, "checked": checked});
            let _ = web.read(cx).raw().evaluate_script(&format!(
                "window.dispatchEvent(new CustomEvent('gpui-share-selection',{{detail:{detail}}}));"));
        }
    }
    pub(crate) fn sync_visibility(&mut self, visible: bool, cx: &mut App) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if let Some(web) = &self.web {
            web.update(cx, |web, _| {
                crate::web_mount::memory_target(web, visible);
                if visible {
                    web.show();
                } else {
                    web.hide();
                }
            });
        }
    }
    fn busy(&self) -> bool {
        self.selection.busy || self.toolbar_busy
    }
    pub(crate) fn sync_preferences(&self, script: &str, cx: &App) {
        if let Some(web) = &self.web {
            let _ = web.read(cx).raw().evaluate_script(script);
        }
    }
}
impl Render for Share {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(web) = &self.web {
            let maximum = f32::from(w.viewport_size().height) * FOOTER_FRACTION;
            if self.maximum != Some(maximum) {
                self.maximum = Some(maximum);
                let _ = web.read(cx).raw().evaluate_script(&format!(
                    "document.documentElement.style.setProperty('--native-share-max-height','{maximum}px');"));
            }
            return div().size_full().child(web.clone());
        }
        let owner = self.owner.clone();
        v_flex()
            .size_full()
            .p_4()
            .gap_2()
            .child(
                self.error
                    .clone()
                    .unwrap_or_else(|| "正在加载分享面板…".into()),
            )
            .child(
                Button::new("cancel-load-share")
                    .ghost()
                    .label("退出分享")
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |s, cx| s.close_conversation_share(cx));
                    }),
            )
    }
}
