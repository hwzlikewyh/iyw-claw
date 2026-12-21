use super::*;

const USER_THUMBNAIL: f32 = 96.;
const GENERATED_HEIGHT: f32 = 256.;

impl PictureTile {
    pub(super) fn media(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::get(cx);
        let size = if self.user {
            USER_THUMBNAIL
        } else {
            GENERATED_HEIGHT
        };
        let mut frame = div()
            .relative()
            .group("message-picture")
            .max_w_full()
            .size(px(size))
            .rounded(px(crate::message_image::CARD_RADIUS))
            .border_1()
            .border_color(colors.border.opacity(0.7))
            .overflow_hidden()
            .bg(colors.muted.opacity(0.3));
        if let Some(image) = &self.image {
            let dimensions = image.render.size(0);
            let width = dimensions.width.0 as f32;
            let height = dimensions.height.0 as f32;
            if !self.user {
                frame = frame
                    .w(px(width * (GENERATED_HEIGHT / height).min(1.)))
                    .h_auto()
                    .aspect_ratio(width / height);
            }
            return frame
                .child(self.open_button(image, cx))
                .when(!self.user, |s| {
                    s.child(
                        div()
                            .absolute()
                            .bottom_1()
                            .left_1()
                            .rounded(px(6.))
                            .px(px(6.))
                            .py(px(2.))
                            .text_size(px(11.))
                            .bg(colors.background.opacity(0.85))
                            .child(format!(
                                "{} × {}px",
                                dimensions.width.0, dimensions.height.0
                            )),
                    )
                })
                .child(self.download_button(cx));
        }
        frame.child(self.loading_status(cx))
    }

    fn open_button(&self, image: &LoadedPicture, cx: &mut Context<Self>) -> Button {
        let colors = Colors::get(cx);
        Button::new("preview-image")
            .accessibility_label(format!("图片附件：{}", self.picture.name))
            .size_full()
            .cursor_pointer()
            .hover(|s| s.opacity(0.85))
            .focus_visible(move |s| s.bg(colors.muted))
            .child(
                img(image.render.clone())
                    .size_full()
                    .object_fit(if self.user {
                        ObjectFit::Cover
                    } else {
                        ObjectFit::Contain
                    }),
            )
            .on_click(cx.listener(|tile, _, w, cx| tile.preview(w, cx)))
    }

    fn download_button(&self, cx: &mut Context<Self>) -> Button {
        let colors = Colors::get(cx);
        Button::new("save-image")
            .accessibility_label("下载图片")
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new("下载图片").build(w, cx))
            .absolute()
            .top_1()
            .right_1()
            .size(px(23.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(colors.background.opacity(0.85))
            .opacity(0.)
            .group_hover("message-picture", |s| s.opacity(1.))
            .focus_visible(move |s| s.opacity(1.).text_color(colors.primary_text()))
            .hover(move |v| v.bg(colors.background).text_color(colors.primary_text()))
            .child(Icon::from(IconName::Download).size(px(14.)))
            .on_click(cx.listener(|tile, _, _, cx| tile.save(cx)))
    }

    fn loading_status(&self, cx: &mut Context<Self>) -> Div {
        let colors = Colors::get(cx);
        let status = v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_1()
            .p_2()
            .text_xs()
            .text_color(colors.muted_fg);
        let label = self.error.clone().unwrap_or_else(|| {
            if self.picture.pending {
                "正在生成图片…".into()
            } else {
                "正在加载图片…".into()
            }
        });
        let status = status.child(
            div()
                .id("image-loading-status")
                .role(Role::Status)
                .aria_label(label.clone())
                .child(label),
        );
        if self.error.is_some() {
            status.child(
                Button::new("retry-image")
                    .accessibility_label("重新加载图片")
                    .px_2()
                    .py_1()
                    .rounded(px(crate::message_image::CARD_RADIUS))
                    .hover(move |s| s.bg(colors.muted))
                    .child("重试")
                    .on_click(cx.listener(|tile, _, _, cx| tile.load(cx))),
            )
        } else {
            status
        }
    }
}
