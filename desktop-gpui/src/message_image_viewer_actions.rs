use super::*;

impl ImageViewer {
    pub(super) fn rotate(&mut self, delta: i32, cx: &mut Context<Self>) {
        if self.rotating.is_some() || self.saving {
            return;
        }
        let rotation = (self.rotation + delta).rem_euclid(360);
        if self.editor.modified() {
            self.rotation = rotation;
            self.render_edited(cx);
            return;
        }
        let original = self.picture.render.clone();
        self.rotating = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { crate::message_image::save::rotate(original, rotation) })
                .await;
            let _ = view.update(cx, |v, cx| {
                match result {
                    Ok(image) => {
                        cx.drop_image(v.displayed.clone(), None);
                        v.displayed = image;
                        v.rotation = rotation;
                        v.pan = point(px(0.), px(0.));
                    }
                    Err(error) => v.error = Some(error),
                }
                v.rotating = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
}
