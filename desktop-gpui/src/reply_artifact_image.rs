use super::*;
use crate::message_image::{LoadedPicture, Picture, PictureHost};
use gpui_kit::assets::IconName;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Photo {
    loading: Option<Task<()>>,
    loaded: Option<LoadedPicture>,
    error: Option<String>,
}

impl Photo {
    pub(super) fn clear(&mut self, cx: &mut App) {
        if let Some(image) = self.loaded.take() {
            cx.drop_image(image.render, None);
        }
        *self = Self::default();
    }
}

impl Artifact {
    fn picture(&self) -> Arc<Picture> {
        Picture::artifact(&self.kind, &self.path, &self.display_name)
    }
}

impl Preview {
    pub(super) fn photo_ready(&self) -> bool {
        self.photo.loaded.is_some()
    }

    pub(super) fn load_photo(&mut self, cx: &mut Context<Self>) {
        self.photo.clear(cx);
        if self.body.is_some()
            || self.item.status != "available"
            || !super::operations::image_artifact(&self.item)
            || self.collection.as_ref().is_some_and(|list| !list.showing)
        {
            return;
        }
        let picture = self.item.picture();
        let api = self.api.clone();
        let renderer = cx.svg_renderer().clone();
        let id = self.item.id;
        self.photo.loading = Some(cx.spawn(async move |panel, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { picture.load(Some(&api), renderer) })
                .await;
            let _ = panel.update(cx, |state, cx| {
                if state.item.id != id {
                    return;
                }
                state.photo.loading = None;
                match result {
                    Ok(photo) => state.photo.loaded = Some(photo),
                    Err(_) => state.photo.error = Some("图片加载失败，请检查文件或链接".into()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn viewer(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(image) = self.photo.loaded.clone() else {
            return;
        };
        let source = self.item.picture();
        let items = self
            .image_group()
            .into_iter()
            .map(|item| {
                if self.item.id == item.id {
                    source.clone()
                } else {
                    item.picture()
                }
            })
            .collect::<Vec<_>>();
        let host = PictureHost {
            reading: false,
            workspace: self.workspace.clone(),
            api: Some(self.api.clone()),
            gallery: items.into(),
        };
        crate::message_image::open_viewer(&host, (source, image), (w, cx));
    }

    fn photo_notice(&self, c: &Colors, cx: &Context<Self>) -> AnyElement {
        let notice = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .text_sm()
            .text_color(c.muted_fg);
        if let Some(error) = &self.photo.error {
            notice
                .child(text(error.clone()))
                .child(
                    self.header_button(("artifact-retry", "重试加载图片", IconName::RefreshCw), cx)
                        .on_click(cx.listener(|s, _, _, cx| s.load_photo(cx))),
                )
                .into_any_element()
        } else {
            notice
                .child(crate::running_badge::spinner(
                    px(16.),
                    c.muted_fg,
                    crate::running_badge::SESSION_PERIOD,
                ))
                .child("正在加载图片…")
                .into_any_element()
        }
    }

    pub(super) fn photo_view(&self, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        let Some(image) = &self.photo.loaded else {
            return self.photo_notice(&c, cx);
        };
        Button::new("artifact-preview-picture")
            .accessibility_label("图片查看器")
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .p_6()
            .bg(c.muted.opacity(0.2))
            .overflow_hidden()
            .cursor_pointer()
            .focus_visible(move |v| v.border_2().border_color(c.primary))
            .child(
                img(image.render.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
            .on_click(cx.listener(|s, _, w, cx| s.viewer(w, cx)))
            .into_any_element()
    }
}
