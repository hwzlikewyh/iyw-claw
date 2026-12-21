use crate::{dialog_controls::Metrics, native_dialog::NativeDialog, service::Service};
use gpui_kit::{component::v_flex, *};
use gpui_webview::WebView;
use std::rc::Rc;

const MAX_HEIGHT: f32 = 672.;
const VIEWPORT_MARGIN: f32 = 32.;

struct ArtifactPreview {
    api: Service,
    route: String,
    item: crate::search::Artifact,
    text: Option<plain::TextPreview>,
    text_task: Option<Task<()>>,
    modal: WeakEntity<NativeDialog>,
    content: Option<Entity<WebView>>,
    #[cfg(windows)]
    clip_stamp: crate::webview_corners::ClipStamp,
    error: Option<String>,
}

pub fn open(
    modal: WeakEntity<NativeDialog>,
    api: Service,
    item: crate::search::Artifact,
    w: &mut Window,
    cx: &mut App,
) {
    let (id, conversation) = (item.id, item.conversation_id);
    let key = uuid::Uuid::new_v4();
    let route = format!(
        "{}/workspace/panel?section=artifact&id={id}&conversation={conversation}&view={key}",
        api.origin
    );
    let preview = cx.new(|_| ArtifactPreview {
        api,
        route,
        item,
        text: None,
        text_task: None,
        modal: modal.clone(),
        content: None,
        #[cfg(windows)]
        clip_stamp: Default::default(),
        error: None,
    });
    let body = preview.clone();
    let replaced = modal.update(cx, |dialog, cx| {
        dialog.replace_search(Rc::new(move |_, _| body.clone().into_any_element()), w, cx)
    });
    if replaced.unwrap_or(false) {
        if preview.read(cx).is_text() {
            preview.update(cx, |s, cx| s.load_text(w, cx));
        } else {
            ArtifactPreview::load(preview.downgrade(), w, cx);
        }
    }
}

impl ArtifactPreview {
    fn load(view: WeakEntity<Self>, w: &mut Window, cx: &mut App) {
        w.defer(cx, move |w, cx| {
            let Ok(Some(builder)) = view.update(cx, |s, cx| {
                s.error = None;
                let builder = s.builder(w, cx).map_err(|error| s.error = Some(error));
                cx.notify();
                builder.ok()
            }) else {
                return;
            };
            crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
                let _ = view.update(cx, |s, cx| {
                    if s.modal.upgrade().is_none_or(|m| m.read(cx).is_closing()) {
                        return;
                    }
                    match result {
                        Ok(web) => s.content = Some(cx.new(|_| web)),
                        Err(error) => {
                            eprintln!("创建成果预览 WebView 失败：{error}");
                            s.error = Some(format!("打开成果预览失败：{error}"));
                        }
                    }
                    cx.notify();
                });
            });
        });
    }

    fn builder(&self, w: &Window, cx: &App) -> Result<wry::WebViewBuilder<'static>, String> {
        let url = url::Url::parse(&self.route).map_err(|error| error.to_string())?;
        let key = url
            .query_pairs()
            .find(|(k, _)| k == "view")
            .ok_or("无效的预览标识")?
            .1
            .into_owned();
        let origin = url.origin();
        let modal = self.modal.clone();
        let context = w.to_async(cx);
        let builder = self.api.panel_builder(&self.route, cx)?;
        Ok(builder.with_ipc_handler(move |req| {
            if req.body() != &key {
                return;
            }
            let Ok(source) = url::Url::parse(&req.uri().to_string()) else {
                return;
            };
            if source.origin() != origin {
                return;
            }
            let modal = modal.clone();
            context
                .spawn(async move |cx| {
                    let _ = cx.update(|w, cx| NativeDialog::dismiss(&modal, w, cx));
                })
                .detach();
        }))
    }
}

impl Render for ArtifactPreview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = (f32::from(w.viewport_size().height) - VIEWPORT_MARGIN).clamp(1., MAX_HEIGHT);
        let surface = v_flex().relative().h(px(height)).w_full().overflow_hidden();
        if let Some(content) = &self.content {
            let surface = surface.child(content.clone());
            #[cfg(windows)]
            let surface = {
                use crate::webview_corners::{clip, Corners};
                let scale = self.modal.upgrade().map_or(1., |m| m.read(cx).scale.get());
                surface.child(clip(content.clone(), Corners::All(crate::motion::ARTIFACT_RADIUS * scale),
                    (self.clip_stamp.clone(), None)))
            };
            return surface;
        }
        if self.is_text() {
            return surface.child(self.text_body(cx));
        }
        surface
            .child(self.status(cx))
            .child(Metrics::new(1., cx).close().top(px(8.)).right(px(8.)))
    }
}
impl ArtifactPreview {
    fn is_text(&self) -> bool {
        self.item.kind == "file"
            && std::path::Path::new(&self.item.path)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
    }

    fn status(&self, cx: &Context<Self>) -> Div {
        let mut state = v_flex().flex_1().items_center().justify_center().child(
            self.error
                .clone()
                .unwrap_or_else(|| "正在加载成果...".into()),
        );
        if self.error.is_some() {
            state = state.child(Metrics::new(1., cx).button("preview-retry", "重试", false).on_click(
                cx.listener(|s, _, w, cx| {
                    if s.is_text() {
                        s.load_text(w, cx);
                    } else {
                        Self::load(cx.weak_entity(), w, cx);
                    }
                }),
            ));
        }
        state
    }
}
#[path = "artifact_text.rs"]
mod plain;
