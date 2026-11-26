use super::{LoadedPicture, Picture};
use crate::{appearance::Colors, service::Service, workspace::Workspace};
use gpui_kit::assets::IconName;
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex, Icon},
    prelude::FluentBuilder,
    *,
};
use std::sync::Arc;

#[path = "message_image_controls.rs"]
mod controls;

#[derive(Clone)]
pub(crate) struct PictureHost {
    pub reading: bool,
    pub api: Option<Service>,
    pub workspace: WeakEntity<Workspace>,
    pub gallery: Arc<[Arc<Picture>]>,
}

struct PictureTile {
    picture: Arc<Picture>,
    host: PictureHost,
    user: bool,
    image: Option<LoadedPicture>,
    visible: bool,
    wide: bool,
    error: Option<String>,
    save_error: Option<String>,
    loading: Option<Task<()>>,
}

pub(crate) fn picture_tile(
    key: SharedString,
    input: (&Arc<Picture>, &PictureHost, &str),
    w: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let (picture, host, role) = input;
    let tile = w.use_keyed_state(key, cx, |window, cx| {
        cx.observe_window_visibility(window, |tile: &mut PictureTile, visibility, _, cx| {
            if !visibility.is_visible() {
                tile.visibility((false, tile.wide), cx);
            }
            cx.notify();
        })
        .detach();
        cx.on_release(|tile: &mut PictureTile, cx| {
            if let Some(image) = tile.image.take() {
                cx.drop_image(image.render, None);
            }
        })
        .detach();
        let tile = PictureTile {
            picture: picture.clone(),
            host: host.clone(),
            user: role == "user",
            image: None,
            visible: false,
            wide: false,
            error: None,
            save_error: None,
            loading: None,
        };
        tile
    });
    tile.update(cx, |tile, _| tile.host = host.clone());
    tile
}

impl PictureTile {
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading.is_some() || self.picture.pending {
            return;
        }
        self.error = None;
        let renderer = cx.svg_renderer().clone();
        let picture = self.picture.clone();
        let api = self.host.api.clone();
        self.loading = Some(cx.spawn(async move |view, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move { picture.load(api.as_ref(), renderer) })
                .await;
            let _ = view.update(cx, |tile, cx| {
                match loaded {
                    Ok(image) => tile.image = Some(image),
                    Err(error) => tile.error = Some(error),
                }
                tile.loading = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn visibility(&mut self, (visible, wide): (bool, bool), cx: &mut Context<Self>) {
        if self.wide != wide {
            self.wide = wide;
            cx.notify();
        }
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if visible {
            self.load(cx);
        } else {
            self.loading = None;
            if let Some(image) = self.image.take() {
                cx.drop_image(image.render, None);
            }
            self.error = None;
        }
        cx.notify();
    }

    fn preview(&self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(image) = &self.image {
            super::viewer::open(&self.host, (self.picture.clone(), image.clone()), w, cx);
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(image) = self.image.clone() else {
            return;
        };
        let view = cx.weak_entity();
        self.save_error = None;
        super::save::save(
            (image, self.picture.name.clone(), 0),
            move |error, cx| {
                let _ = view.update(cx, |tile, cx| {
                    tile.save_error = error;
                    cx.notify();
                });
            },
            cx,
        );
    }
    fn card(&self, media: Div, cx: &App) -> Div {
        let colors = Colors::get(cx);
        let mut body = v_flex().min_w_0();
        if self.user {
            body = body.child(media);
        } else {
            let title = if self.picture.generated {
                "图片生成"
            } else {
                "图片展示"
            };
            let content = h_flex()
                .items_start()
                .gap_3()
                .mt(px(10.))
                .when(!self.wide, |s| s.flex_col())
                .when(!self.picture.caption.is_empty(), |s| {
                    s.child(
                        div()
                            .min_w_0()
                            .when(self.wide, |s| s.flex_1())
                            .text_xs()
                            .text_color(colors.muted_fg)
                            .child(self.picture.caption.clone()),
                    )
                })
                .child(media.flex_shrink_0());
            body = body
                .w_full()
                .rounded(px(crate::message_image::CARD_RADIUS))
                .p_3()
                .border_1()
                .border_color(colors.border.opacity(0.7))
                .bg(colors.muted.opacity(0.2))
                .child(
                    h_flex()
                        .gap(px(6.))
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(
                            Icon::from(IconName::Image)
                                .size(px(14.))
                                .text_color(colors.primary),
                        )
                        .child(title),
                )
                .child(content);
        }
        body
    }
}

impl Render for PictureTile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let media = self.media(cx);
        let body = self.card(media, cx);
        let owner = cx.weak_entity();
        body.relative()
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let visible =
                            window.is_visible() && window.content_mask().bounds.intersects(&bounds);
                        cx.defer(move |cx| {
                            let _ = owner.update(cx, |tile, cx| {
                                tile.visibility((visible, f32::from(bounds.size.width) >= 448.), cx)
                            });
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when_some(self.save_error.clone(), |s, error| s.child(error))
    }
}
