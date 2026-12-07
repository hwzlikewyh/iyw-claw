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
#[path = "conversation_plugin_draft.rs"]
mod draft;
pub(crate) use draft::DraftDirectory;
#[path = "collapsed_plugin_rail.rs"]
mod rail;
#[path = "project_terminal.rs"]
mod terminal;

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
    #[cfg(target_os = "windows")]
    clip_stamp: crate::webview_corners::ClipStamp,
    visible: bool,
    pub(crate) expanded: bool,
    error: Option<String>,
    pending_plugin: Option<crate::composer_plugin::Plugin>,
    pending_terminal: Option<serde_json::Value>,
    pending_file: Option<String>,
    plugin_listener_ready: bool,
    rail_tabs: Vec<rail::RailTab>,
    pub(crate) draft_directory: Option<DraftDirectory>,
    promotion: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum PanelEvent {
    PluginOpenReady,
    PluginRail { tabs: Vec<rail::RailTab> },
    DraftDirectory { request: String },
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
    pub(crate) fn close_file_tabs(&self,cx:&App) {
        if let Some(web)=&self.web {
            let detail=serde_json::json!({"view":self.key});
            let _=web.read(cx).raw().evaluate_script(&format!("window.dispatchEvent(new CustomEvent('gpui-close-file-tabs',{{detail:{detail}}}));"));
        }
    }
    pub(crate) fn sync_app_preferences(&self,script:&str,cx:&App) {
        if let Some(web)=&self.web {let _=web.read(cx).raw().evaluate_script(script);}
    }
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
            query.append_pair("draftEditor", "1").append_pair("nativeDraft", "1");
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
            #[cfg(target_os = "windows")]
            clip_stamp: Default::default(),
            modal: None,
            error: None,
            visible: true,
            expanded: false,
            pending_plugin: None,
            pending_terminal: None,
            pending_file: None,
            plugin_listener_ready: false,
            rail_tabs: Vec::new(),
            draft_directory: (tool == Tool::Auxiliary && session.is_none() && folder.is_none()).then(Default::default),
            promotion: None,
        }
    }

    pub(super) fn matches(&self, workspace: &Workspace) -> bool {
        self.epoch == workspace.epoch
            && self.scope == workspace.tool_scope()
            && self.agent == workspace.selector_scope().0
    }

    pub(super) fn set_open(&mut self, open: bool, cx: &mut App) {
        if let Some(web) = &self.web {
            crate::web_mount::memory_target(web.read(cx), open);
        }
        self.set_visible(open, cx);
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
                            if s.tool == Tool::Auxiliary && s.owner.upgrade()
                                .is_some_and(|owner| !owner.read(cx).auxiliary_open) {
                                crate::web_mount::memory_target(&web, false);
                            }
                            if !s.visible {
                                web.hide();
                            }
                            s.web = Some(cx.new(|_| web));
                            #[cfg(target_os = "windows")]
                            s.clip_stamp.set(None);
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
                if !url::Url::parse(&req.uri().to_string()).is_ok_and(|u| u.origin() == origin && u.path().trim_end_matches('/') == "/workspace/panel") {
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
            #[cfg(target_os = "windows")]
            if self.tool == Tool::Artifacts && self.modal.is_some() {
                use crate::webview_corners::{clip, Corners};
                let radius = crate::motion::CONVERSATION_TOOLS_RADIUS;
                return panel.relative().rounded(px(radius)).child(web.clone())
                    .child(clip(web.clone(), Corners::All(radius), (self.clip_stamp.clone(), None)));
            }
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
