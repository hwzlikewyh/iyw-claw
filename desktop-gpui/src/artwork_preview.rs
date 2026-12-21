use super::*;
use crate::service::Service;
use serde_json::{json, Value};
use std::{cell::Cell, rc::Rc};

pub(crate) fn format(name: &str) -> Option<&'static str> {
    let format = |path: &str| {
        let ext = path.rsplit_once('.')?.1;
        ["ai", "psd", "svg", "gif"].into_iter().find(|kind| ext.eq_ignore_ascii_case(kind))
    };
    if name.starts_with("https://") || name.starts_with("http://") {
        let parsed = url::Url::parse(name).ok()?;
        return format(&parsed.path().replace("%2E", ".").replace("%2e", "."));
    }
    format(name).or_else(|| format(name.split(['?', '#']).next()?))
}

pub(crate) struct Artwork {
    web: Option<Entity<WebView>>,
    #[cfg(windows)]
    gif: Option<Entity<crate::gif_player::Player>>,
    #[cfg(windows)]
    psd: Option<AnyView>,
    #[cfg(windows)]
    active: std::sync::Arc<std::sync::atomic::AtomicBool>,
    shown: bool,
    error: bool,
    radius: f32,
    excluded: Rc<Cell<Option<Bounds<Pixels>>>>,
    #[cfg(windows)]
    clip: crate::webview_corners::ClipStamp,
}
impl Artwork {
    pub(crate) fn open((api, source): (&Service, Value), w: &mut Window, cx: &mut App) -> Entity<Self> {
        let view = cx.new(|cx| {
            cx.on_release(|s: &mut Self, cx| {
                #[cfg(windows)]
                s.active.store(false, std::sync::atomic::Ordering::Relaxed);
                if let Some(web) = s.web.take() {
                    web.update(cx, |web, _| {
                        let _ = web.raw().evaluate_script("window.dispatchEvent(new Event('iyw-preview-close'))");
                        web.hide();
                    });
                }
            })
            .detach();
            Self {
                web: None,
                shown: true,
                #[cfg(windows)]
                gif: None,
                #[cfg(windows)]
                psd: None,
                #[cfg(windows)]
                active: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
                error: false,
                radius: 0.,
                excluded: Default::default(),
                #[cfg(windows)]
                clip: Default::default(),
            }
        });
        Self::mount(view, (api, source), w, cx)
    }
    fn mount(view: Entity<Self>, (api, source): (&Service, Value), w: &mut Window, cx: &mut App) -> Entity<Self> {
        #[cfg(windows)]
        if source["kind"] == "psd" && source.get("src").is_none() {
            if let Some(path) = local_path(&source) {
                let target = view.downgrade();
                let active = view.read(cx).active.clone();
                let api = api.clone();
                w.spawn(cx, async move |cx| {
                    let doc = cx
                        .background_executor()
                        .spawn(async move { crate::reply_artifacts::load_psd(path, &active) })
                        .await;
                    let _ = cx.update(|w, cx| {
                        let Some(view) = target.upgrade() else { return };
                        if let Some(doc) = doc {
                            let body = doc.mount(api, cx);
                            view.update(cx, |v, cx| {
                                v.psd = Some(body);
                                cx.notify();
                            });
                        } else {
                            Self::web(view, (&api, source), w, cx);
                        }
                    });
                })
                .detach();
                return view;
            }
        }
        #[cfg(windows)]
        if source["kind"] == "gif" {
            let gif = if let Some(src) = source["src"].as_str() {
                let frames = source["expectedFrames"].as_u64().map(|n| n as usize);
                Some(crate::gif_player::Player::remote((api.clone(), src.into(), frames), w, cx))
            } else {
                local_path(&source).map(|path| crate::gif_player::Player::file(path, w, cx))
            };
            view.update(cx, |s, _| {
                s.error = gif.is_none();
                s.gif = gif;
            });
            return view;
        }
        Self::web(view, (api, source), w, cx)
    }
    fn web(view: Entity<Self>, (api, source): (&Service, Value), w: &mut Window, cx: &mut App) -> Entity<Self> {
        let target = view.downgrade();
        let url = format!("{}/workspace/panel?section=artwork", api.origin);
        let Ok(builder) = api.panel_builder(&url, cx) else {
            view.update(cx, |s, _| s.error = true);
            return view;
        };
        // 不把文件路径和临时下载地址放入页面 URL 或导航历史。
        let script=format!("if (window === window.top && location.origin === {} && location.search === '?section=artwork') window.__iywArtwork = {};",
            json!(api.origin),source);
        let builder = builder.with_initialization_script_for_main_only(script, true);
        crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
            let _ = target.update(cx, |s, cx| {
                match result {
                    Ok(mut web) => {
                        if !s.shown {
                            web.hide();
                        }
                        s.web = Some(cx.new(|_| web));
                    }
                    Err(_) => s.error = true,
                }
                cx.notify();
            });
        });
        view
    }
    pub(crate) fn show(&mut self, shown: bool, cx: &mut App) {
        self.shown = shown;
        if let Some(web) = &self.web {
            web.update(cx, |v, _| if shown { v.show() } else { v.hide() });
        }
        #[cfg(windows)]
        if let Some(gif) = &self.gif {
            gif.update(cx, |s, cx| s.set_shown(shown, cx));
        }
    }

    pub(crate) fn set_radius(&mut self, radius: f32, cx: &mut Context<Self>) {
        self.radius = radius;
        cx.notify();
    }
    pub(crate) fn exclude(&mut self, bounds: Option<Bounds<Pixels>>, cx: &mut Context<Self>) {
        self.excluded.set(bounds);
        cx.notify();
    }
}
impl Render for Artwork {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut frame = div().size_full().relative().min_h_0();
        #[cfg(windows)]
        if let Some(psd) = &self.psd {
            return frame.child(psd.clone());
        }
        #[cfg(windows)]
        if let Some(gif) = &self.gif {
            return frame.child(gif.clone());
        }
        let Some(web) = &self.web else {
            return frame.child(if self.error {
                "无法加载设计文件，请关闭后重试。"
            } else {
                "正在加载设计文件…"
            });
        };
        frame = frame.child(web.clone());
        #[cfg(windows)]
        {
            frame = frame.child(crate::webview_corners::clip(
                web.clone(),
                crate::webview_corners::Corners::Bottom(self.radius),
                (self.clip.clone(), Some(self.excluded.clone())),
            ));
        }
        frame
    }
}

#[cfg(windows)]
fn local_path(source: &Value) -> Option<std::path::PathBuf> {
    let root = std::path::Path::new(source["root"].as_str()?);
    let file = std::path::Path::new(source["file"].as_str()?);
    if !root.is_absolute() || file.file_name()? != file.as_os_str() {
        return None;
    }
    Some(root.join(file))
}
