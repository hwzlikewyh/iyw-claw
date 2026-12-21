use crate::choice_menu::ChoiceMenu;
use super::*;
const MIN_WIDTH: f32 = 260.;
const GAP_REM: f32 = 0.75;
const COMPACT_PAGES_REM: f32 = 23.;
const FOOTER_SPACE_REM: f32 = 2.5;
#[derive(Default, Clone, Copy)]
pub(super) struct Layout {
    pub mobile: bool,
    pub rem: f32,
    pub width: f32,
    pub height: f32,
    pub reserved: f32,
    pub card: f32,
}
impl Layout {
    pub(super) fn columns(self) -> usize {
        let gap = GAP_REM * self.rem;
        (((self.width + gap) / (MIN_WIDTH + gap)).floor() as usize).max(1)
    }
    pub(super) fn capacity(self) -> usize {
        if self.width <= 0. || self.height <= 0. || self.card <= 0. {
            return PAGE_SIZES[0];
        }
        let gap = GAP_REM * self.rem;
        let rows = ((self.height - self.reserved + gap) / (self.card + gap)).floor();
        self.columns() * (rows as usize).max(1)
    }
}
impl Layout {
    pub(super) fn measure(
        &self,
        (scroll, children): (&ScrollHandle, Vec<Bounds<Pixels>>),
        w: &mut Window,
        (owner, cx): (WeakEntity<Market>, &mut App),
    ) {
        let [first, .., grid, footer] = children.as_slice() else { return };
        let viewport = scroll.bounds();
        let width = f32::from(grid.size.width);
        let height = f32::from(viewport.size.height);
        if width <= 0. || height <= 0. {
            return;
        }
        let top = if self.mobile { 22. } else { 26. };
        let reserved =
            f32::from(grid.origin.y - first.origin.y + footer.size.height) + top + FOOTER_SPACE_REM * self.rem;
        if (width - self.width).abs() <= 1.
            && (height - self.height).abs() <= 1.
            && (reserved - self.reserved).abs() <= 1.
        {
            return;
        }
        w.defer(cx, move |_, cx| {
            let _ = owner.update(cx, |s, cx| {
                if (width - s.layout.width).abs() > 1. {
                    s.layout.card = 0.;
                }
                s.layout.width = width;
                s.layout.height = height;
                s.layout.reserved = reserved;
                cx.notify();
            });
        });
    }
}
impl Market {
    pub(super) fn loading(&self) -> bool {
        self.pending > 0 && self.items.is_empty()
    }
    pub(super) fn go(&mut self, page: usize, w: &mut Window, cx: &mut Context<Self>) {
        if page == self.page {
            return;
        }
        self.icons.remember_page();
        self.page = page;
        self.scroll.set_offset(Point::default());
        if !self.query.read(cx).focus_handle(cx).is_focused(w) {
            self.first_title.focus(w, cx);
        }
        cx.notify();
    }
    pub(super) fn footer(&self, total: usize, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let start = if total == 0 { 0 } else { (self.page - 1) * self.size + 1 };
        let end = total.min(self.page * self.size);
        let range = if self.loading() {
            "正在读取目录…".into()
        } else {
            format!("第 {start}–{end} 项，共 {total} 项")
        };
        let mut footer = h_flex()
            .w_full()
            .flex_shrink_0()
            .min_w_0()
            .flex_wrap()
            .gap_4()
            .mt_5()
            .border_t_1()
            .border_color(c.border)
            .pt_4()
            .text_size(px(13.));
        if total == 0 && !self.errors.is_empty() {
            return div();
        }
        footer = footer
            .child(div().mr_auto().text_color(c.muted_fg).when(self.layout.mobile, |v| v.w_full()).child(range));
        footer
            .child(h_flex().gap_2().child(div().text_color(c.muted_fg).child("每页")).child(self.sizes(cx)))
            .child(div().id("market-footer-pages").child(self.pages(total, false, cx)))
    }
    fn sizes(&self, cx: &Context<Self>) -> AnyElement {
        let label = format!("自动（{} 项）", self.layout.capacity());
        let current = if self.automatic { 0 } else { self.size };
        let owner = cx.weak_entity();
        Button::new("market-size")
            .outline()
            .small()
            .rounded_md()
            .px_2()
            .h(px(if self.layout.mobile { 44. } else { 32. }))
            .label(if current == 0 { label.clone() } else { current.to_string() })
            .accessibility_label("每页")
            .dropdown_caret(true)
            .disabled(self.loading())
            .choices("每页", move |menu| {
                for size in std::iter::once(0).chain(PAGE_SIZES) {
                    let owner = owner.clone();
                    let name = if size == 0 { label.clone() } else { size.to_string() };
                    menu.option(name, current == size, move |_, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.automatic = size == 0;
                            s.size = if s.automatic { s.layout.capacity() } else { size };
                            s.page = 1;
                            s.scroll.set_offset(Point::default());
                            cx.notify();
                        });
                    });
                }
            })
            .into_any_element()
    }
    pub(super) fn pages(&self, total: usize, quick: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let pages = total.div_ceil(self.size);
        let current = self.page.min(pages);
        let disabled = self.loading() || pages == 0;
        let compact = self.layout.width > 0. && self.layout.width < self.layout.rem * COMPACT_PAGES_REM;
        let mut bar = h_flex().min_w_0().max_w_full().flex_wrap().gap_2()
            .when(quick, |v| v.ml_auto().justify_end());
        if quick {
            let text = if !self.errors.is_empty() && total == 0 {
                "暂时不可用".into()
            } else if self.loading() {
                "正在读取目录…".into()
            } else {
                format!("{total} 项 · {current} / {pages} 页")
            };
            bar = bar.child(div().text_xs().text_color(c.muted_fg).child(text));
        }
        let icon_steps = quick || compact;
        let mut nav = h_flex().flex_shrink_0().gap_1()
            .child(self.step((false, icon_steps), disabled || current <= 1, cx));
        let shown: std::collections::BTreeSet<_> = [1, current, pages]
            .into_iter()
            .chain((!compact).then_some([current.saturating_sub(1), current + 1]).into_iter().flatten())
            .filter(|n| *n > 0 && *n <= pages)
            .collect();
        let mut last = 0;
        for page in shown {
            if page > last + 1 {
                nav = nav.child(div().text_xs().text_color(c.muted_fg).child("…"));
            }
            let selected = page == self.page;
            let fill = if selected { c.foreground } else { transparent_black() };
            let ink = if selected { c.background } else { c.foreground };
            let hover = if selected { c.foreground.opacity(0.9) } else { c.muted };
            nav = nav.child(
                gpui_kit::base::Button::new(("market-page", page))
                    .accessibility_label(format!("第 {page} 页"))
                    .selected(selected)
                    .size_8().flex_shrink_0().flex().items_center().justify_center()
                    .rounded(px(8.)).text_sm().bg(fill).text_color(ink)
                    .disabled(disabled).cursor_pointer()
                    .when(selected, |b| b.font_weight(FontWeight::SEMIBOLD))
                    .hover(move |b| b.bg(hover).text_color(ink))
                    .focus_visible(move |b| b.shadow(vec![BoxShadow::new(px(0.), px(0.), c.primary.opacity(0.5))
                        .spread_radius(px(3.))]))
                    .child(page.to_string())
                    .on_click(cx.listener(move |s, _, w, cx| s.go(page, w, cx))),
            );
            last = page;
        }
        bar.child(nav.child(self.step((true, icon_steps), disabled || current >= pages, cx)))
    }
    fn step(&self, (next, quick): (bool, bool), disabled: bool, cx: &Context<Self>) -> Button {
        let (label, icon) =
            if next { ("下一页", IconName::ChevronRight) } else { ("上一页", IconName::ChevronLeft) };
        let page = if next { self.page + 1 } else { self.page.saturating_sub(1).max(1) };
        Button::new(label)
            .ghost()
            .small()
            .rounded_md()
            .accessibility_label(label)
            .tooltip(label)
            .disabled(disabled)
            .when(quick, |b| b.size_8().icon(icon))
            .when(!quick, |b| b.label(label).h_8())
            .on_click(cx.listener(move |s, _, w, cx| s.go(page, w, cx)))
    }
}
