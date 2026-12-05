use super::*;
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{ActiveTheme, Icon},
};

impl Pdf {
    pub(super) fn content(&self, cx: &Context<Self>) -> Div {
        if self.pages == 0 {
            return self.status_view(cx);
        }
        let colors = Colors::get(cx);
        let owner = cx.weak_entity();
        self.layout.set_scroll_handler(move |_, w, cx| {
            let owner = owner.clone();
            w.defer(cx, move |w, cx| {
                let _ = owner.update(cx, |s, cx| s.scrolled(w, cx));
            });
        });
        let owner = cx.weak_entity();
        let width = self.width.max(self.page_size(self.widest_page).0 + PAGE_PADDING);
        let pages = list(self.layout.clone(), move |page, _, cx| {
            owner.upgrade().map_or_else(
                || div().into_any_element(),
                |owner| {
                    owner
                        .read(cx)
                        .page_view(page, &owner, cx)
                        .into_any_element()
                },
            )
        })
        .w(px(width))
        .h_full()
        .py_4();
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("native-pdf-pages")
                    .size_full()
                    .rounded_b(px(self.bottom_radius))
                    .pb(px(if self.bottom_radius > 0. { 2. } else { 0. }))
                    .overflow_x_scroll()
                    .bg(colors.background.blend(colors.muted.opacity(0.3)))
                    .child(pages),
            )
            .child(self.corner_cover(cx))
    }

    fn corner_cover(&self, cx: &App) -> impl IntoElement {
        let radius = px(self.bottom_radius);
        let backdrop = Colors::get(cx).background.blend(cx.theme().overlay);
        // 与 GPUI Kit RoundedFrameCover 相同，补上矩形滚动裁剪的角部遮罩。
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                if radius <= px(0.) {
                    return;
                }
                for (corner, direction) in [
                    (point(bounds.left(), bounds.bottom()), 1.),
                    (bounds.bottom_right(), -1.),
                ] {
                    let mut path = PathBuilder::fill();
                    path.move_to(corner);
                    path.line_to(point(corner.x + radius * direction, corner.y));
                    path.arc_to(
                        point(radius, radius),
                        px(0.),
                        false,
                        direction > 0.,
                        point(corner.x, corner.y - radius),
                    );
                    path.close();
                    if let Ok(path) = path.build() {
                        w.paint_path(path, backdrop);
                    }
                }
            },
        )
        .absolute()
        .inset_0()
    }

    fn page_view(&self, page: usize, owner: &Entity<Self>, cx: &App) -> Div {
        let (width, height) = self.page_size(page);
        let paper = div()
            .id(("pdf-page", page))
            .role(Role::Image)
            .aria_label(format!(
                "PDF 第 {} 页{}",
                page + 1,
                match self.images.get(&page) {
                    Some(Ok(_)) => "",
                    Some(Err(_)) => "（加载失败）",
                    None => "（正在加载）",
                }
            ))
            .w(px(width))
            .h(px(height))
            .flex_shrink_0()
            .bg(white())
            .shadow_sm();
        let paper = match self.images.get(&page) {
            Some(Ok(image)) => paper.child(img(image.clone()).size_full()),
            Some(Err(error)) => paper.child(self.page_error((page, error), owner, cx)),
            None => paper.child(
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(Colors::get(cx).muted_fg)
                    .child(text(format!("正在加载第 {} 页…", page + 1))),
            ),
        };
        div()
            .w_full()
            .flex()
            .justify_center()
            .pb(px(PAGE_GAP))
            .child(paper)
    }

    fn page_error(&self, (page, error): (usize, &str), owner: &Entity<Self>, cx: &App) -> Div {
        let owner = owner.downgrade();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .p_4()
            .text_sm()
            .text_color(Colors::get(cx).danger())
            .child(text(error.to_owned()))
            .child(
                Button::new(("retry-pdf-page", page))
                    .accessibility_label("重新加载此页")
                    .child(Icon::from(IconName::RotateCcw).size(px(16.)))
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.images.remove(&page);
                            s.request_page(page, cx);
                        });
                    }),
            )
    }
}
