use super::*;
use crate::{native_dialog::NativeDialog, service::Service};
use gpui_kit::component::button::{Button as Action, ButtonVariants};
use gpui_webview::WebView;
use serde::Deserialize;
use std::path::Path;
#[path = "plugin_window.rs"]
mod plugin_window;
#[path = "conversation_tool_events.rs"]
mod events;

pub(crate) struct ToolSurface {
    api: Option<Service>,
    owner: WeakEntity<Workspace>,
    epoch: u64,
    scope: (Option<i32>, Option<i32>),
    agent: String,
    tool: Tool,
    route: String,
    key: String,
    pub(super) modal: Option<WeakEntity<NativeDialog>>,
    web: Option<Entity<WebView>>,
    visible: bool,
    pub(crate) expanded: bool,
    error: Option<String>,
    pending_plugin: Option<crate::composer_plugin::Plugin>,
    plugin_listener_ready: bool,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum PanelEvent {
    PluginOpenReady,
    OpenPluginWindow {
        #[serde(flatten)]
        input: plugin_window::OpenPlugin,
    },
    CancelPluginWindow { request: String },
    Close,
    OpenBrowser,
    ExpandPlugin { expanded: bool },
    PrepareEditor { slug: String, version: String },
    ReadPluginModel {
        request: String,
        conversation: i64,
    },
    AddPlugin {
        plugin: crate::composer_plugin::Plugin,
    },
    Attach {
        path: String,
        #[serde(default)]
        directory: bool,
    },
}
#[derive(Deserialize)]
struct Envelope {
    view: String,
    #[serde(flatten)]
    event: PanelEvent,
}

impl ToolSurface {
    pub(crate) fn sync_browser_visibility(&self, visible: bool, cx: &App) {
        if let Some(web) = &self.web {
            let script=format!("localStorage.setItem('workspace:browser-visible','{visible}');window.dispatchEvent(new StorageEvent('storage',{{key:'workspace:browser-visible',newValue:'{visible}'}}))");
            let _ = web.read(cx).raw().evaluate_script(&script);
        }
    }
    pub(super) fn new(
        tool: Tool,
        (folder, session, agent): (Option<i32>, Option<i32>, &str),
        (api, owner, epoch): (Option<Service>, WeakEntity<Workspace>, u64),
    ) -> Self {
        let key = uuid::Uuid::new_v4().to_string();
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query
            .append_pair("section", tool.section())
            .append_pair("view", &key)
            .append_pair("agent", agent);
        if tool == Tool::Auxiliary && session.is_none() {
            query.append_pair("draftEditor", "1");
        }
        if tool == Tool::Auxiliary {
            query.append_pair("pluginWindows", "1");
        }
        if let Some(id) = folder {
            query.append_pair("folder", &id.to_string());
        }
        if let Some(id) = session {
            query.append_pair("conversation", &id.to_string());
        }
        Self {
            api,
            owner,
            epoch,
            scope: (folder, session),
            agent: agent.to_owned(),
            tool,
            route: format!("/workspace/panel?{}", query.finish()),
            key,
            web: None,
            modal: None,
            error: None,
            visible: true,
            expanded: false,
            pending_plugin: None,
            plugin_listener_ready: false,
        }
    }

    pub(super) fn matches(&self, workspace: &Workspace) -> bool {
        self.epoch == workspace.epoch
            && self.scope == workspace.tool_scope()
            && self.agent == workspace.selector_scope().0
    }

    pub(super) fn resume_editor(&mut self, slug: &str, version: &str) {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("openEditor", slug)
            .append_pair("editorVersion", version)
            .finish();
        self.route.push('&');
        self.route.push_str(&query);
    }

    pub(crate) fn set_visible(&mut self, visible: bool, cx: &mut App) {
        self.visible = visible;
        if let Some(web) = &self.web {
            web.update(cx, |v, _| if visible { v.show() } else { v.hide() });
        }
    }

    pub(super) fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        let builder = self.builder(w, cx);
        let view = cx.weak_entity();
        match builder {
            Err(error) => self.error = Some(error),
            Ok(builder) => crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
                let _ = view.update(cx, |s, cx| {
                    match result {
                        Ok(mut web) => {
                            if !s.visible {
                                web.hide();
                            }
                            s.web = Some(cx.new(|_| web));
                            if let Err(error) = s.flush_plugin_open(cx) {
                                eprintln!("加载辅助面板后打开插件失败：{error}");
                                s.error = Some(error);
                            }
                        }
                        Err(e) => s.error = Some(format!("面板加载失败：{e}")),
                    }
                    cx.notify();
                });
            }),
        }
        cx.notify();
    }

    fn builder(
        &self,
        w: &Window,
        cx: &Context<Self>,
    ) -> Result<wry::WebViewBuilder<'static>, String> {
        let api = self.api.as_ref().ok_or("请通过工作台启动器连接本地后端")?;
        let origin = url::Url::parse(&api.origin)
            .map_err(|e| e.to_string())?
            .origin();
        let key = self.key.clone();
        let view = cx.weak_entity();
        let context = w.to_async(cx);
        Ok(api
            .panel_builder(&format!("{}{}", api.origin, self.route), cx)?
            .with_ipc_handler(move |req| {
                if !url::Url::parse(&req.uri().to_string()).is_ok_and(|u| u.origin() == origin) {
                    return;
                }
                let Ok(message) = serde_json::from_str::<Envelope>(req.body()) else {
                    return;
                };
                if message.view != key {
                    return;
                }
                let view = view.clone();
                context
                    .spawn(async move |cx| {
                        let _ = view.update_in(cx, |s, w, cx| s.handle(message.event, w, cx));
                    })
                    .detach();
            }))
    }
}

impl Render for ToolSurface {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = v_flex().w_full().min_h_0().overflow_hidden();
        let panel = if self.modal.is_some() {
            panel.h(px(
                (f32::from(w.viewport_size().height) - 32.).clamp(1., 736.)
            ))
        } else {
            panel.h_full()
        };
        if let Some(web) = &self.web {
            return panel.child(web.clone());
        }
        let mut status = panel.items_center().justify_center().gap_2().child(
            self.error
                .clone()
                .unwrap_or_else(|| format!("正在加载{}…", self.tool.name())),
        );
        if self.error.is_some() {
            status = status.child(
                Action::new("retry-panel")
                    .outline()
                    .label("重试")
                    .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
            );
        }
        status.child(
            Action::new("dismiss-panel")
                .ghost()
                .label("关闭")
                .on_click(cx.listener(|s, _, w, cx| s.handle(PanelEvent::Close, w, cx))),
        )
    }
}
