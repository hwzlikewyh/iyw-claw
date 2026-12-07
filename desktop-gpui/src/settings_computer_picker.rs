use super::*;
use gpui_kit::component::WindowExt;
use std::{collections::HashMap, sync::Arc};
#[path = "settings_computer_picker_tiles.rs"]
mod tiles;
#[path = "settings_computer_picker_view.rs"]
mod view;
#[path="settings_computer_unshareable.rs"] mod unshareable;
pub(super) struct Picker {
    api: Service,
    windows: Vec<Value>,
    state: Value,
    status: Value,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    loading: bool,
    busy: bool,
    error: Option<String>,
    notice: String,
    show_unshareable: bool,
    generation: u64,
    feed: Entity<event_feed::Feed>,
}
impl Picker {
    pub(super) fn open(api: Service, w: &mut Window, cx: &mut App) {
        let picker = cx.new(|cx| Self::new(api, cx));
        w.open_dialog(cx, move |dialog, w, _| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            dialog
                .title(label(&["picker", "title"]))
                .w((w.viewport_size().width - px(32.)).min(px(1024.)))
                .child(picker.clone())
        });
    }
    fn new(api: Service, cx: &mut Context<Self>) -> Self {
        let feed = cx.new(|_| event_feed::Feed::default());
        cx.observe(&feed, |s, feed, cx| {
            let value = feed.read(cx).value.clone();
            if value.is_object() {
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
            busy: false,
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
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        self.generation += 1;
        let (api, feed, generation) = (self.api.clone(), self.feed.clone(), self.generation);
        if pictures {
            self.clear_images(cx);
        }
        cx.spawn(async move |view, cx| {
            event_feed::Feed::connect(&feed, &api, ("computer://state", None), cx).await;
            let result = cx
                .background_executor()
                .spawn(async move {
                    let windows =
                        api.call::<Vec<Value>>("computer_list_shareable_windows", json!({}))?;
                    let status = api.call::<Value>("computer_status", json!({}))?;
                    let state = api.call::<Value>("computer_shared_state", json!({}))?;
                    Ok::<_, String>((windows, status, state))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.loading = false;
                match result {
                    Ok((windows, status, state)) => {
                        s.windows = windows;
                        s.status = status;
                        s.state = state;
                        s.load_images(cx);
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn load_images(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self
            .windows
            .iter()
            .filter(|w| w["notGrantable"].is_null())
            .filter_map(|w| w["targetId"].as_str())
            .filter(|id| !self.images.contains_key(*id))
            .map(str::to_owned)
            .collect();
        let (api, generation, renderer) =
            (self.api.clone(), self.generation, cx.svg_renderer().clone());
        cx.spawn(async move |view, cx| {
            for id in ids {
                if view.upgrade().is_none() {
                    break;
                }
                let (client, key, renderer) = (api.clone(), id.clone(), renderer.clone());
                let image = cx
                    .background_executor()
                    .spawn(async move {
                        let source = client
                            .call::<Option<String>>(
                                "computer_window_thumbnail",
                                json!({"targetId":key}),
                            )
                            .ok()
                            .flatten()?;
                        let bytes = crate::account_data::decode_image(
                            source
                                .split_once(',')
                                .map_or(source.as_str(), |(_, data)| data),
                        )
                        .ok()?;
                        crate::account_data::raster_image(bytes)?
                            .to_image_data(renderer)
                            .ok()
                    })
                    .await;
                if view
                    .update(cx, |s, cx| {
                        if s.generation != generation {
                            return false;
                        }
                        s.images.insert(id, image);
                        cx.notify();
                        true
                    })
                    .ok()
                    != Some(true)
                {
                    break;
                }
            }
        })
        .detach();
    }
    fn run(&mut self, (command, input): (&'static str, Value), cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        self.notice.clear();
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, input) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(value) => {
                        if value["skipped"].as_u64().unwrap_or(0) > 0 {
                            s.notice = label(&["picker", "skipped"])
                                .replace("{count}", &value["skipped"].to_string());
                        }
                        if value.is_array() {
                            s.state["shared"] = value;
                        } else if value.is_object() && value["shared"].is_array() {
                            s.state = value;
                        } else {
                            s.load(false, cx);
                        }
                    }
                    Err(error) => s.error = Some(error),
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
