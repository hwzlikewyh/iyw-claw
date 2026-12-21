use crate::{appearance::Colors, service::Service};
use gpui_kit::{
    assets::IconName,
    base::slider::{SliderEvent, SliderState},
    component::{
        button::{Button, ButtonVariants},
        h_flex, v_flex, Disableable, Icon, Sizable,
    },
    prelude::FluentBuilder,
    *,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[path = "gif_controls.rs"]
mod controls;
#[path = "gif_decoder.rs"]
mod decoder;

#[derive(Clone)]
enum Source {
    File(PathBuf, Option<PathBuf>),
    Remote(Service, String),
}
impl Source {
    fn open(self) -> Result<decoder::Decoder, String> {
        use std::io::Read;
        let bytes = match self {
            Self::File(path, root) => {
                let path = path.canonicalize().map_err(|_| "无法打开 GIF 文件。")?;
                if let Some(root) = root {
                    let root = root.canonicalize().map_err(|_| "工作区不可访问。")?;
                    if !path.starts_with(root) {
                        return Err("文件不在工作区内。".into());
                    }
                }
                let file = std::fs::File::open(path).map_err(|_| "无法打开 GIF 文件。")?;
                if !file.metadata().is_ok_and(|m| m.is_file()) {
                    return Err(decoder::INVALID.into());
                }
                let mut data = Vec::new();
                file.take(decoder::MAX_BYTES as u64 + 1).read_to_end(&mut data).map_err(|_| decoder::INVALID)?;
                data
            }
            Self::Remote(api, src) => api
                .request_bytes("fetch_remote_image", serde_json::json!({"url":src}))
                .map_err(|_| "无法读取文件。请检查访问权限和文件链接后重试。")?,
        };
        decoder::start(bytes)
    }
}

pub(crate) struct Player {
    source: Source,
    expected: Option<usize>,
    decoder: Option<decoder::Decoder>,
    frame: Option<decoder::Frame>,
    slider: Entity<SliderState>,
    focus: FocusHandle,
    index: usize,
    zoom: f32,
    playing: bool,
    visible: bool,
    shown: bool,
    error: Option<String>,
    saving: bool,
    notice: Option<String>,
    pending: Option<Task<()>>,
    timer: Option<Task<()>>,
}

impl Player {
    pub(crate) fn file(path: PathBuf, w: &mut Window, cx: &mut App) -> Entity<Self> {
        Self::new((Source::File(path, None), None), w, cx)
    }

    pub(crate) fn workspace((root, path): (PathBuf, PathBuf), w: &mut Window, cx: &mut App) -> Entity<Self> {
        Self::new((Source::File(path, Some(root)), None), w, cx)
    }

    pub(crate) fn remote(
        (api, src, expected): (Service, String, Option<usize>),
        w: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        Self::new((Source::Remote(api, src), expected), w, cx)
    }

    fn new((source, expected): (Source, Option<usize>), w: &mut Window, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let slider = cx.new(|_| SliderState::new().min(0.).max(1.).step(1.));
            cx.subscribe_in(&slider, w, |s: &mut Player, _, e: &SliderEvent, w, cx| {
                if let SliderEvent::Change(position) = e {
                    s.seek(position.end().round() as usize, w, cx);
                }
            })
            .detach();
            cx.on_release(|s: &mut Player, cx| s.release_frame(cx)).detach();
            cx.observe_window_visibility(w, |s: &mut Player, v, _, cx| {
                s.visible = v.is_visible();
                if !s.visible {
                    s.timer = None;
                }
                cx.notify();
            })
            .detach();
            let mut player = Self {
                source,
                expected,
                decoder: None,
                frame: None,
                slider,
                focus: cx.focus_handle(),
                index: 0,
                zoom: 1.,
                playing: !cx.reduce_motion(),
                visible: w.is_visible(),
                shown: true,
                error: None,
                saving: false,
                notice: None,
                pending: None,
                timer: None,
            };
            player.load(w, cx);
            player
        })
    }

    pub(crate) fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown == shown {
            return;
        }
        self.shown = shown;
        if !shown {
            self.timer = None;
        }
        cx.notify();
    }

    fn release_frame(&mut self, cx: &mut App) {
        if let Some(frame) = self.frame.take() {
            cx.drop_image(frame.image, None);
        }
    }

    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.timer = None;
        self.decoder = None;
        self.error = None;
        self.release_frame(cx);
        let source = self.source.clone();
        self.pending = Some(cx.spawn_in(w, async move |owner, cx| {
            let result = cx.background_executor().spawn(async move { source.open() }).await;
            let _ = owner.update_in(cx, |s, w, cx| {
                s.pending = None;
                match result {
                    Ok(decoder) => {
                        let max = decoder.count.saturating_sub(1).max(1) as f32;
                        s.slider.update(cx, |f, cx| f.set_max(max, w, cx));
                        s.index = 0;
                        s.decoder = Some(decoder);
                        s.request(w, cx);
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn seek(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.decoder else { return };
        self.index = index % d.count;
        self.playing = false;
        self.timer = None;
        if self.frame.as_ref().is_none_or(|f| f.index != self.index) || self.pending.is_some() {
            self.request(w, cx);
        }
        cx.notify();
    }

    fn request(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.decoder else { return };
        d.target.store(self.index, std::sync::atomic::Ordering::Relaxed);
        if self.pending.is_some() || self.error.is_some() {
            return;
        }
        let frames = d.frames.clone();
        if d.requests.try_send(d.target.clone()).is_err() {
            self.error = Some(decoder::INVALID.into());
            cx.notify();
            return;
        }
        let start = Instant::now();
        self.pending = Some(cx.spawn_in(w, async move |owner, cx| {
            let result = frames.recv().await.unwrap_or_else(|_| Err(decoder::INVALID.into()));
            let _ = owner.update_in(cx, |s, w, cx| {
                s.pending = None;
                match result {
                    Ok(frame) if s.index == frame.index => {
                        s.release_frame(cx);
                        let index = frame.index;
                        s.frame = Some(frame);
                        s.slider.update(cx, |f, cx| f.set_value(index as f32, w, cx));
                        s.schedule(start.elapsed(), w, cx);
                    }
                    Ok(_) => s.request(w, cx),
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        }));
    }

    fn schedule(&mut self, elapsed: Duration, w: &mut Window, cx: &mut Context<Self>) {
        if !self.visible
            || !self.shown
            || !self.playing
            || self.error.is_some()
            || self.timer.is_some()
            || self.pending.is_some()
        {
            return;
        }
        let (Some(d), Some(frame)) = (&self.decoder, &self.frame) else { return };
        if d.count == 1 {
            return;
        }
        let delay = frame.delay.saturating_sub(elapsed);
        self.timer = Some(cx.spawn_in(w, async move |owner, cx| {
            cx.background_executor().timer(delay).await;
            let _ = owner.update_in(cx, |s, w, cx| {
                s.timer = None;
                if let Some(d) = &s.decoder {
                    s.index = (s.index + 1) % d.count;
                    s.request(w, cx);
                }
            });
        }));
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &self.decoder else { return };
        if self.saving {
            return;
        }
        self.saving = true;
        self.notice = None;
        let bytes = d.bytes.clone();
        let title = match &self.source {
            Source::File(path, _) => path.file_name().and_then(|v| v.to_str()).unwrap_or("animation.gif"),
            Source::Remote(..) => "animation.gif",
        };
        let original = match &self.source {
            Source::File(path, _) => Some(path.clone()),
            _ => None,
        };
        let choice = cx.prompt_for_new_path(std::path::Path::new("."), Some(title));
        cx.spawn(async move |view, cx| {
            let status = match choice.await {
                Ok(Ok(Some(path))) => {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            if let (Some(original), Ok(chosen)) = (original, path.canonicalize()) {
                                if original.canonicalize().ok().as_ref() == Some(&chosen) {
                                    return Err("请另选保存位置，原文件已保留。".into());
                                }
                            }
                            crate::message_image::write_image(&path, &bytes)
                        })
                        .await;
                    Some(result.err().unwrap_or_else(|| "文件已保存".into()))
                }
                Ok(Ok(None)) => None,
                _ => Some("无法选择保存位置。".into()),
            };
            let _ = view.update(cx, |s, cx| {
                s.notice = status;
                s.saving = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
