use super::*;
use std::collections::VecDeque;

const MAX_THUMBNAILS: usize = 20;

#[derive(Default)]
pub(super) struct Queue {
    waiting: VecDeque<String>,
    recent: VecDeque<String>,
    active: Option<(String, Task<()>)>,
}

impl Picker {
    pub(super) fn retain_images(&mut self, cx: &mut App) {
        let ids = self
            .windows
            .iter()
            .filter(|w| w["notGrantable"].is_null())
            .filter_map(|w| w["targetId"].as_str())
            .collect::<std::collections::HashSet<_>>();
        self.images.retain(|id, image| {
            if ids.contains(id.as_str()) {
                return true;
            }
            if let Some(image) = image.take() {
                cx.drop_image(image, None);
            }
            false
        });
        self.queue.recent.extend(self.images.keys().cloned());
    }

    pub(super) fn request_thumbnail(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.loading
            || self.images.contains_key(id)
            || self.queue.active.as_ref().is_some_and(|(active, _)| active == id)
            || self.queue.waiting.iter().any(|key| key == id)
        {
            return;
        }
        self.queue.waiting.push_back(id.to_owned());
        if self.queue.waiting.len() > MAX_THUMBNAILS {
            self.queue.waiting.pop_front();
        }
        self.next_thumbnail(cx);
    }

    // 只读可见卡片，串行解码。切页、关闭和刷新时丢弃未开始的请求。
    fn next_thumbnail(&mut self, cx: &mut Context<Self>) {
        if self.queue.active.is_some() {
            return;
        }
        let Some(id) = self.queue.waiting.pop_front() else {
            return;
        };
        let (api, generation, renderer) = (self.api.clone(), self.generation, cx.svg_renderer().clone());
        let active = id.clone();
        let key = id.clone();
        let task = cx.spawn(async move |view, cx| {
            let image = cx
                .background_executor()
                .spawn(async move {
                    let source = api
                        .call::<Option<String>>("computer_window_thumbnail", json!({"targetId":key}))
                        .ok()
                        .flatten()?;
                    let bytes = crate::account_data::decode_image(
                        source.split_once(',').map_or(source.as_str(), |(_, data)| data),
                    )
                    .ok()?;
                    crate::account_data::raster_image(bytes)?
                        .to_image_data(renderer)
                        .ok()
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.queue.active = None;
                s.images.insert(id.clone(), image);
                s.queue.recent.push_back(id);
                while s.queue.recent.len() > MAX_THUMBNAILS {
                    let Some(old) = s.queue.recent.pop_front() else {
                        break;
                    };
                    if let Some(Some(image)) = s.images.remove(&old) {
                        cx.drop_image(image, None);
                    }
                }
                s.next_thumbnail(cx);
                cx.notify();
            });
        });
        self.queue.active = Some((active, task));
    }
}
