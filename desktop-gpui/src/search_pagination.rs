use super::*;

impl Search {
    pub(super) fn pages(&self, cx: &Context<Self>) -> Div {
        let prev = self.page > 1;
        let next = if self.files {
            self.page < self.rows.total_pages
        } else {
            self.rows.next.is_some()
        };
        let label = if self.files {
            format!("{} / {}", self.page, self.rows.total_pages.max(1))
        } else {
            self.page.to_string()
        };
        let mut bar = h_flex().justify_end().gap(px(8.));
        if !prev && !next {
            return bar;
        }
        bar = bar.px_2().py_2();
        for (forward, name, glyph, disabled) in [
            (
                false,
                "上一页",
                gpui_kit::assets::IconName::ChevronLeft,
                !prev,
            ),
            (
                true,
                "下一页",
                gpui_kit::assets::IconName::ChevronRight,
                !next,
            ),
        ] {
            if forward {
                bar = bar.child(div().text_xs().text_color(Colors::get(cx).muted_fg).child(label.clone()));
            }
            bar = bar.child(
                Colors::get(cx).button(name, name, Icon::from(glyph).size_4())
                    .size_8().rounded_full()
                    .styles(|s| s.disabled(|v| v.opacity(0.45)))
                    .disabled(disabled || self.loading.is_some())
                    .on_click(cx.listener(move |s, _, _, cx| s.turn_page(forward, cx))),
            );
        }
        bar
    }
}
