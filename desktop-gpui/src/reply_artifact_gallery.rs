use super::*;
use gpui_kit::assets::IconName;

impl Preview {
    pub(super) fn image_navigation(&self, cx: &Context<Self>) -> Option<Div> {
        let images = image_group(&self.images);
        let index = images.iter().position(|item| item.id == self.item.id)?;
        if images.len() < 2 {
            return None;
        }
        let c = Colors::get(cx);
        Some(
            h_flex()
                .justify_end()
                .gap_2()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(c.border)
                .child(self.image_button((index > 0, index, true), cx))
                .child(div().text_xs().text_color(c.muted_fg).child(format!(
                    "{} / {}",
                    index + 1,
                    images.len()
                )))
                .child(self.image_button((index + 1 < images.len(), index, false), cx)),
        )
    }

    fn image_button(&self, (enabled, index, previous): (bool, usize, bool), cx: &Context<Self>) -> Button {
        let (key, label, icon) = if previous {
            ("artifact-image-prev", "上一张图片", IconName::ChevronLeft)
        } else {
            ("artifact-image-next", "下一张图片", IconName::ChevronRight)
        };
        self.header_button((key, label, icon), cx)
            .disabled(!enabled || self.operations.read(cx).busy())
            .on_click(cx.listener(move |s, _, w, cx| s.select_image((index, previous), w,cx)))
    }

    fn select_image(&mut self, (index, previous): (usize,bool), w:&mut Window, cx: &mut Context<Self>) {
        let images = image_group(&self.images);
        let next = if previous {
            index.saturating_sub(1)
        } else {
            index + 1
        };
        let Some(item) = images.get(next).cloned() else {
            return;
        };
        self.item = item;
        self.body = FileContent::open((&self.item,Some(&self.api),None,false),w,cx);
        if self.fullscreen {
            if let Some(body)=&self.body {body.set_radius(0.,cx);}
        }
        self.image_cache = RetainAllImageCache::new(cx);
        self.menu = None;
        self.error = None;
        self.operations.update(cx, |ops, cx| ops.clear_feedback(cx));
        cx.notify();
    }
}

fn image_group(items: &[Artifact]) -> Vec<Artifact> {
    items
        .iter()
        .filter(|item| item.status == "available" && super::operations::image_artifact(item))
        .cloned()
        .collect()
}
