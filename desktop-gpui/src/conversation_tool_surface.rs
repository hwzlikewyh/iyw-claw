use super::*;
use crate::{native_dialog::NativeDialog, service::Service};
use gpui_kit::component::button::{Button as Action, ButtonVariants};
use gpui_webview::WebView;
use serde::Deserialize;
use std::path::Path;

pub(crate) struct ToolSurface {
    api: Option<Service>,
    owner: WeakEntity<Workspace>,
    epoch: u64,
    scope: (Option<i32>, Option<i32>),
    tool: Tool,
    route: String,
    key: String,
    pub(super) modal: Option<WeakEntity<NativeDialog>>,
    web: Option<Entity<WebView>>,
    visible: bool,
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum PanelEvent {
    Close,
    OpenBrowser,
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
            tool,
            route: format!("/workspace/panel?{}", query.finish()),
            key,
            web: None,
            modal: None,
            error: None,
            visible: true,
        }
    }

    pub(super) fn matches(&self, scope: (Option<i32>, Option<i32>), epoch: u64) -> bool {
        self.scope == scope && self.epoch == epoch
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

    fn handle(&self, event: PanelEvent, w: &mut Window, cx: &mut App) {
        if !self.visible
            || self
                .modal
                .as_ref()
                .is_some_and(|m| m.upgrade().is_none_or(|m| m.read(cx).is_closing()))
        {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if owner.read(cx).epoch != self.epoch {
            return;
        }
        if matches!(event, PanelEvent::OpenBrowser) && self.tool == Tool::Auxiliary {
            owner.update(cx, |s, cx| {
                s.auxiliary.take();
                if !s.browser.as_ref().is_some_and(|b| b.read(cx).opened()) {
                    s.toggle_browser(w, cx);
                }
                cx.notify();
            });
            return;
        }
        if let PanelEvent::Attach { path, directory } = event {
            let target = Path::new(&path);
            let Some(name) = target.file_name().filter(|_| target.is_absolute()) else {
                return;
            };
            let file = crate::attachment::Attachment {
                id: uuid::Uuid::new_v4().to_string(),
                name: name.to_string_lossy().into_owned(),
                source: path.clone(),
                path,
                directory,
                image: false,
            };
            owner.update(cx, |s, cx| s.insert_attachment(&file, w, cx));
        }
        if let Some(dialog) = &self.modal {
            NativeDialog::dismiss(dialog, w, cx);
        } else {
            owner.update(cx, |s, cx| {
                s.auxiliary.take();
                cx.notify();
            });
        }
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
