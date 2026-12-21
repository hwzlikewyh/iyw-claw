use super::*;
use gpui_kit::component::{button::Button, input::Input, v_flex, ActiveTheme, Sizable};
use gpui_kit::prelude::FluentBuilder;
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

#[path = "browser_frames.rs"]
mod frames;
#[path = "browser_chromix_input.rs"]
mod input;
#[path = "browser_chromix_view.rs"]
mod view;
#[path = "browser_viewport.rs"]
mod viewport;

const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(5);
static EPOCH: AtomicU64 = AtomicU64::new(1);

#[derive(PartialEq)]
struct Page {
    host: String,
    id: String,
    generation: u64,
    blank: bool,
}

pub(super) struct Surface {
    page: Page,
    api: Service,
    commands: async_channel::Sender<Value>,
    events: async_channel::Sender<Notice>,
    link: Option<frames::Link>,
    epoch: u64,
    subscription: Option<String>,
    frame: Option<Arc<RenderImage>>,
    viewport: (u32, u32),
    rect: Rc<Cell<Bounds<Pixels>>>,
    field: Entity<InputState>,
    shown: bool,
    window_visible: bool,
    error: Option<String>,
    layout: viewport::Layout,
    first_frame: Option<Task<()>>,
    retried: bool,
    focus_target: bool,
    moves: Vec<Value>,
    flushing: bool,
    pressed: Option<MouseButton>,
}

impl Browser {
    pub(super) fn sync_surface(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.current().filter(|t| {
            self.state.full && !self.disconnected && self.closing.as_ref() != Some(&t.id)
        }) else {
            self.surface = None;
            return;
        };
        let page = Page {
            host: self.state.host.clone(),
            id: tab.id.clone(),
            generation: tab.generation,
            blank: tab.url == "about:blank",
        };
        if self
            .surface
            .as_ref()
            .is_some_and(|s| s.read(cx).page == page)
        {
            return;
        }
        let surface = cx.new(|cx| Surface::new(self, page, (w, cx)));
        self.surface = Some(surface);
    }
}

impl Surface {
    fn new(b: &Browser, page: Page, (w, cx): (&mut Window, &mut Context<Self>)) -> Self {
        let field = Self::text_input(w, cx);
        cx.on_release(|s: &mut Self, cx| s.stop(cx)).detach();
        cx.observe_window_visibility(w, |s: &mut Self, state, _, cx| {
            s.window_visible = state.is_visible();
            s.sync(cx);
        })
        .detach();
        cx.observe_window_activation(w, |s: &mut Self, w, _| {
            if w.is_window_active() {
                s.request_focus();
            }
        })
        .detach();
        let mut surface = Self {
            page,
            api: b.api.clone(),
            commands: b.commands.clone(),
            events: b.events.clone(),
            link: None,
            epoch: 0,
            subscription: None,
            frame: None,
            viewport: (1, 1),
            rect: Rc::default(),
            field,
            shown: b.visible
                && b.owner
                    .upgrade()
                    .is_some_and(|owner| owner.read(cx).dialog_count == 0),
            window_visible: w.is_visible(),
            error: None,
            layout: Default::default(),
            first_frame: None,
            retried: false,
            focus_target: b.state.transfers,
            moves: Vec::new(),
            flushing: false,
            pressed: None,
        };
        surface.sync(cx);
        surface
    }

    fn request_focus(&self) {
        if self.focus_target && self.shown && self.window_visible && !self.page.blank {
            let _ = self
                .commands
                .try_send(json!({"action":"focus","tab":self.page.id}));
        }
    }

    pub(super) fn rejected(&mut self, command: &Value, reason: String, cx: &mut Context<Self>) {
        if command["tab"] != self.page.id || !self.shown || !self.window_visible {
            return;
        }
        if command["action"] == "resize" {
            self.retry_size(cx);
        } else if command["id"].as_str() == self.subscription.as_deref() {
            self.stop(cx);
            self.error = Some(if reason.starts_with("The browser") {
                "网页未能接收输入，请重新连接画面。".into()
            } else {
                reason
            });
            cx.notify();
        }
    }

    pub(super) fn handoff_frame(&self) -> Option<Arc<RenderImage>> {
        self.frame.clone()
    }

    pub(super) fn epoch(&self) -> u64 {
        self.epoch
    }

    pub(super) fn set_shown(&mut self, value: bool, cx: &mut Context<Self>) {
        if self.shown == value {
            return;
        }
        self.shown = value;
        self.sync(cx);
    }

    fn release_frame(&mut self, cx: &mut App) {
        if let Some(image) = self.frame.take() {
            cx.drop_image(image, None);
        }
    }

    fn stop(&mut self, cx: &mut App) {
        self.epoch = 0;
        self.subscription = None;
        self.flushing = false;
        self.moves.clear();
        self.pressed = None;
        self.first_frame = None;
        self.layout = Default::default();
        self.link = None;
        self.release_frame(cx);
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        if !self.shown || !self.window_visible {
            self.stop(cx);
        } else if self.link.is_none() {
            self.retried = false;
            self.start(cx);
        }
        cx.notify();
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        let epoch = EPOCH.fetch_add(1, Ordering::Relaxed);
        self.epoch = epoch;
        let request = json!({"host":self.page.host,"tab":self.page.id});
        let (tx, rx) = async_channel::bounded(1);
        if let Err(error) = frames::reader(self.api.clone(), request, tx) {
            self.error = Some(error);
            return;
        }
        let task = cx.spawn(async move |view, cx| {
            while let Ok(event) = rx.recv().await {
                if view
                    .update(cx, |s, cx| {
                        if s.epoch == epoch {
                            s.receive(event, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        if !self.page.blank {
            self.watch_first_frame(cx);
        }
        self.link = Some(frames::Link {
            _task: task,
            socket: None,
        });
    }

    fn watch_first_frame(&mut self, cx: &mut Context<Self>) {
        let epoch = self.epoch;
        self.first_frame = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(FIRST_FRAME_TIMEOUT).await;
            let _ = view.update(cx, |s, cx| {
                if s.epoch != epoch || s.frame.is_some() || !s.shown || !s.window_visible {
                    return;
                }
                s.stop(cx);
                if s.retried {
                    s.error = Some("网页画面连接超时，请重新连接。".into());
                } else {
                    s.retried = true;
                    s.start(cx);
                }
                cx.notify();
            });
        }));
    }

    fn receive(&mut self, event: frames::Event, cx: &mut Context<Self>) {
        use frames::Event;
        match event {
            Event::Connected(socket) => {
                if let Some(link) = &mut self.link {
                    link.socket = Some(socket);
                }
                return;
            }
            Event::Ready(id) => {
                self.subscription = Some(id);
                self.rect.set(Bounds::default());
            }
            Event::Frame(frame, viewport, done) => {
                self.first_frame = None;
                self.release_frame(cx);
                self.align_input(&frame, viewport, cx);
                self.frame = Some(frame);
                let _ = done.try_send(());
            }
            Event::State(state) => {
                let _ = self.events.try_send(Notice::FrameState(self.epoch, state));
                return;
            }
            Event::Failed(error) => {
                self.first_frame = None;
                self.subscription = None;
                self.release_frame(cx);
                self.error = Some(error);
            }
        }
        cx.notify();
    }
}
