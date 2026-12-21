use super::*;
use gpui_kit::component::WindowExt;
use std::{collections::HashMap, sync::Arc};
#[path = "settings_computer_picker_actions.rs"]
mod actions;
#[path = "settings_computer_picker_layout.rs"]
mod layout;
#[path = "settings_computer_picker_levels.rs"]
mod levels;
#[path = "settings_computer_thumbnails.rs"]
mod thumbnails;
#[path = "settings_computer_picker_tiles.rs"]
mod tiles;
#[path = "settings_computer_unshareable.rs"]
mod unshareable;
#[path = "settings_computer_picker_view.rs"]
mod view;
pub(crate) struct Picker {
    api: Service,
    windows: Vec<Value>,
    state: Value,
    status: Value,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    loading: bool,
    pending: Option<(String, String)>,
    state_revision: u64,
    queue: thumbnails::Queue,
    error: Option<String>,
    notice: String,
    show_unshareable: bool,
    generation: u64,
    feed: Entity<event_feed::Feed>,
}
impl Picker {
    pub(crate) fn title() -> &'static str {
        crate::native_language::active_catalog()["ComputerUse"]["picker"]["title"]
            .as_str()
            .unwrap_or("把窗口共享给智能体")
    }

    pub(crate) fn changing(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn open(api: Service, w: &mut Window, cx: &mut App) {
        let picker = cx.new(|cx| Self::new(api, cx));
        w.open_dialog(cx, move |dialog, w, cx| {
            let busy = picker.read(cx).changing();
            dialog
                .entrance(crate::motion::FORM_ENTRANCE)
                .centered()
                .p_0()
                .close_button(false)
                .overlay_closable(!busy)
                .keyboard(!busy)
                .w((w.viewport_size().width - px(32.)).min(w.rem_size() * 64.))
                .rounded(px(crate::dialog_controls::CONTROL_RADIUS))
                .overflow_hidden()
                .content({
                    let view = picker.clone();
                    move |body, _, _| body.min_h_0().gap_0().overflow_hidden().child(view.clone())
                })
        });
    }
    pub(crate) fn new(api: Service, cx: &mut Context<Self>) -> Self {
        let feed = cx.new(|_| event_feed::Feed::default());
        cx.observe(&feed, |s, feed, cx| {
            let value = feed.read(cx).value.clone();
            if value["shared"].is_array() {
                s.state_revision += 1;
                s.state = value;
                cx.notify();
            }
        })
        .detach();
        cx.on_release(|s: &mut Self, cx| {
            s.clear_images(cx);
            s.feed.update(cx, |feed, _| feed.release());
        })
        .detach();
        let mut s = Self {
            api,
            windows: vec![],
            state: Value::Null,
            status: Value::Null,
            images: HashMap::new(),
            loading: false,
            pending: None,
            state_revision: 0,
            queue: Default::default(),
            error: None,
            notice: String::new(),
            show_unshareable: false,
            generation: 0,
            feed,
        };
        s.load(true, cx);
        s
    }
    fn clear_images(&mut self, cx: &mut App) {
        for image in self.images.drain().filter_map(|(_, image)| image) {
            cx.drop_image(image, None);
        }
    }
    fn load(&mut self, pictures: bool, cx: &mut Context<Self>) {
        if self.loading || self.changing() {
            return;
        }
        self.loading = true;
        self.error = None;
        self.generation += 1;
        self.queue = Default::default();
        let revision = self.state_revision;
        let (api, feed, generation) = (self.api.clone(), self.feed.clone(), self.generation);
        if pictures {
            self.clear_images(cx);
        }
        cx.spawn(async move |view, cx| {
            if generation == 1 {
                event_feed::Feed::connect(&feed, &api, ("computer://state", None), cx).await;
            }
            let bg = cx.background_executor();
            let windows = api.read_async::<Vec<Value>>(bg, "computer_list_shareable_windows", json!({}));
            let status = api.read_async::<Value>(bg, "computer_status", json!({}));
            let shared = api.read_async::<Value>(bg, "computer_shared_state", json!({}));
            let result = (windows.await, status.await, shared.await);
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.loading = false;
                match result {
                    (Ok(windows), Ok(status), Ok(state)) => {
                        s.windows = windows;
                        s.status = status;
                        if s.state_revision == revision {
                            s.state = state;
                        }
                        s.retain_images(cx);
                    }
                    (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => {
                        s.error = Some(error);
                        s.windows.clear();
                        s.clear_images(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn shared<'a>(&'a self, window: &'a Value) -> &'a Value {
        if self.state.is_null() {
            return window;
        }
        self.state["shared"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|v| v["targetId"] == window["targetId"])
            .unwrap_or(&Value::Null)
    }
    fn screen_level(&self) -> &str {
        self.state["screen"]["level"].as_str().unwrap_or("none")
    }
}

fn app_name(window: &Value) -> String {
    window["appName"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| label(&["picker", "unnamedApp"]))
}
