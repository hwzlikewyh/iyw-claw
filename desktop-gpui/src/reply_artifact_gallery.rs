use super::*;
use gpui_kit::assets::IconName;

impl Preview {
    pub(super) fn image_navigation(&self, cx: &Context<Self>) -> Option<Div> {
        if self.item.status != "available" || !super::operations::image_artifact(&self.item) {
            return None;
        }
        let images = self.image_group();
        let c = Colors::get(cx);
        let mut toolbar = h_flex()
            .justify_end()
            .gap_2()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(c.border)
            .flex_shrink_0();
        if let Some(index) = images
            .iter()
            .position(|item| item.id == self.item.id)
            .filter(|_| images.len() > 1)
        {
            toolbar = toolbar
                .child(self.image_button((index > 0, index, true), cx))
                .child(div().text_xs().text_color(c.muted_fg).child(format!(
                    "{} / {}",
                    index + 1,
                    images.len()
                )))
                .child(self.image_button((index + 1 < images.len(), index, false), cx));
        }
        Some(
            toolbar.child(
                self.header_button(("artifact-viewer", "图片查看器", IconName::Maximize2), cx)
                    .disabled(!self.photo_ready() || self.operations.read(cx).busy())
                    .on_click(cx.listener(|s, _, w, cx| s.viewer(w, cx))),
            ),
        )
    }

    pub(super) fn photo_scroll(
        &mut self,
        event: &ScrollEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.body.is_some() || self.operations.read(cx).busy() {
            return;
        }
        let images = self.image_group();
        if images.len() < 2 {
            return;
        }
        let Some(index) = images.iter().position(|entry| entry.id == self.item.id) else {
            return;
        };
        let Some(step) = self.image_wheel.direction(event) else {
            return;
        };
        cx.stop_propagation();
        if step == 0 || (step < 0 && index == 0) {
            return;
        }
        self.select_image((index, step < 0), w, cx);
    }

    fn image_button(
        &self,
        (enabled, index, previous): (bool, usize, bool),
        cx: &Context<Self>,
    ) -> Button {
        let (key, label, icon) = if previous {
            ("artifact-image-prev", "上一张图片", IconName::ChevronLeft)
        } else {
            ("artifact-image-next", "下一张图片", IconName::ChevronRight)
        };
        self.header_button((key, label, icon), cx)
            .disabled(!enabled || self.operations.read(cx).busy())
            .on_click(cx.listener(move |s, _, w, cx| s.select_image((index, previous), w, cx)))
    }

    fn select_image(
        &mut self,
        (index, previous): (usize, bool),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let images = self.image_group();
        let next = if previous {
            index.saturating_sub(1)
        } else {
            index + 1
        };
        let Some(item) = images.get(next).copied().cloned() else {
            return;
        };
        self.replace_item(item, w, cx);
    }

    pub(super) fn image_group(&self) -> Vec<&Artifact> {
        let items = self
            .collection
            .as_ref()
            .map_or(&self.images, |list| &list.items);
        items
            .iter()
            .filter(|item| item.status == "available" && super::operations::image_artifact(item))
            .collect()
    }
}
