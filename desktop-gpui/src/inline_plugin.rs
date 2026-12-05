use crate::{
    message_image::PictureHost, motion::DialogLayout, native_dialog::NativeDialog,
    service::Service, workspace::Workspace,
};
use gpui_kit::{base::Button, component::v_flex, *};
use gpui_webview::WebView;
use serde::Deserialize;
use serde_json::Value;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

const INLINE_HEIGHT: f32 = 362.;

#[derive(Clone, PartialEq)]
pub(crate) struct Reference {
    pub instance: String,
    pub tool: String,
}

impl Reference {
    pub(crate) fn read(meta: &Value, tool: &str) -> Option<Self> {
        let instance = meta["iyw-claw.plugin-app"]["instanceId"].as_str()?;
        if instance.trim().is_empty() || tool.is_empty() {
            return None;
        }
        Some(Self {
            instance: instance.into(),
            tool: tool.into(),
        })
    }
}

#[derive(Clone, Default)]
pub(crate) struct Editors(Rc<RefCell<HashMap<String, Entity<Editor>>>>);

struct Editor {
    app: Reference,
    conversation: i32,
    owner: WeakEntity<Workspace>,
    api: Service,
    web: Option<Entity<WebView>>,
    error: Option<String>,
    loading: bool,
    mount: u64,
    modal: Option<WeakEntity<NativeDialog>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DisplayMode {
    view: String,
    instance_id: String,
    conversation_id: i32,
    fullscreen: bool,
}

pub(crate) fn tile(app: &Reference, host: &PictureHost, w: &mut Window, cx: &mut App) -> Div {
    let row = div()
        .w_full()
        .h(px(INLINE_HEIGHT))
        .flex_shrink_0()
        .overflow_hidden();
    let (Some(api), Some(conversation)) = (&host.api, host.conversation) else {
        return row;
    };
    if host.editors_hidden {
        return row;
    }
    let mut editors = host.editors.0.borrow_mut();
    let editor = editors
        .entry(app.instance.clone())
        .or_insert_with(|| {
            cx.new(|_| Editor {
                app: app.clone(),
                conversation,
                owner: host.workspace.clone(),
                api: api.clone(),
                web: None,
                error: None,
                loading: false,
                mount: 0,
                modal: None,
            })
        })
        .clone();
    if editor.read(cx).modal.is_some() {
        return row;
    }
    // 虚拟列表卸载时隐藏子窗口；归档、滚动和全屏共用已打开的画布。
    let handle = editor.clone();
    let key = SharedString::from(format!("inline-editor:{}", editor.entity_id()));
    w.use_keyed_state(key, cx, move |_, cx| {
        let generation = handle.update(cx, |s, _| {
            s.mount += 1;
            s.mount
        });
        cx.on_release(move |_: &mut (), cx| {
            handle.update(cx, |s, cx| {
                if s.mount == generation && s.modal.is_none() {
                    if let Some(web) = &s.web {
                        web.update(cx, |web, _| web.hide());
                    }
                }
            });
        })
        .detach();
    });
    row.child(editor)
}

impl Editor {
    fn load(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.loading || self.web.is_some() {
            return;
        }
        self.loading = true;
        self.error = None;
        let builder = self.builder(w, cx);
        let view = cx.weak_entity();
        match builder {
            Ok(builder) => crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
                let _ = view.update(cx, |s, cx| {
                    s.loading = false;
                    match result {
                        Ok(mut web) => {
                            web.hide();
                            s.web = Some(cx.new(|_| web));
                        }
                        Err(error) => s.error = Some(error),
                    }
                    cx.notify();
                });
            }),
            Err(error) => {
                self.loading = false;
                self.error = Some(error);
            }
        }
    }

    fn builder(
        &self,
        w: &Window,
        cx: &Context<Self>,
    ) -> Result<wry::WebViewBuilder<'static>, String> {
        let mut url = url::Url::parse(&self.api.origin).map_err(|e| e.to_string())?;
        let key = uuid::Uuid::new_v4().to_string();
        url.set_path("/workspace/panel");
        url.query_pairs_mut()
            .append_pair("section", "inline-plugin")
            .append_pair("view", &key)
            .append_pair("instance", &self.app.instance)
            .append_pair("tool", &self.app.tool)
            .append_pair("conversation", &self.conversation.to_string());
        let owner = cx.weak_entity();
        let context = w.to_async(cx);
        let origin = url.origin();
        let conversation = self.conversation;
        let instance = self.app.instance.clone();
        Ok(self
            .api
            .panel_builder(url.as_str(), cx)?
            .with_visible(false)
            .with_ipc_handler(move |req| {
                let Ok(sender) = url::Url::parse(&req.uri().to_string()) else {
                    return;
                };
                if sender.origin() != origin
                    || sender.path().trim_end_matches('/') != "/workspace/panel"
                {
                    return;
                }
                let Ok(mode) = serde_json::from_str::<DisplayMode>(req.body()) else {
                    return;
                };
                if mode.view != key
                    || mode.instance_id != instance
                    || mode.conversation_id != conversation
                {
                    return;
                }
                let owner = owner.clone();
                context
                    .spawn(async move |cx| {
                        let _ = owner.update_in(cx, |s, w, cx| s.display(mode.fullscreen, w, cx));
                    })
                    .detach();
            }))
    }

    fn display(&mut self, full: bool, w: &mut Window, cx: &mut Context<Self>) {
        if !full {
            if let Some(modal) = &self.modal {
                NativeDialog::dismiss(modal, w, cx);
            }
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if self.modal.is_some()
            || !owner.read(cx).active(self.conversation)
            || owner.read(cx).dialog_count > 0
        {
            return;
        }
        let editor = cx.entity();
        let modal = owner.update(cx, |workspace, cx| {
            workspace.open_native_dialog(
                (
                    DialogLayout::FileFullscreen,
                    "插件编辑器",
                    Rc::new(move |w, _| {
                        div()
                            .w_full()
                            .h(w.viewport_size().height)
                            .child(editor.clone())
                            .into_any_element()
                    }),
                    Rc::new(|_| true),
                ),
                w,
                cx,
            )
        });
        self.modal = Some(modal.downgrade());
        cx.observe_release(&modal, |s, _, cx| {
            s.modal = None;
            if let Some(web) = &s.web {
                web.update(cx, |web, _| {
                    web.hide();
                    let _ = web
                        .raw()
                        .evaluate_script("window.dispatchEvent(new Event('gpui-inline-exit'))");
                });
            }
            cx.notify();
        })
        .detach();
        cx.notify();
    }
}

impl Render for Editor {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = v_flex().size_full().min_w_0().overflow_hidden();
        if let Some(web) = &self.web {
            if !web.read(cx).visible() {
                web.update(cx, |web, _| web.show());
            }
            return body.child(web.clone());
        }
        if let Some(error) = &self.error {
            return body
                .items_center()
                .justify_center()
                .child(error.clone())
                .child(
                    Button::new("retry-inline-plugin")
                        .accessibility_label("重新打开编辑器")
                        .child("重试")
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.load(w, cx);
                            cx.notify();
                        })),
                );
        }
        if !self.loading {
            self.load(w, cx);
        }
        body.items_center()
            .justify_center()
            .child("正在加载编辑器…")
    }
}
