use super::*;
use std::sync::{Arc, LazyLock};

fn file_icon(markdown: bool) -> impl IntoElement {
    static MARKDOWN: LazyLock<Arc<Image>> = LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            include_bytes!("../../public/scenario-cases/markdown-file.svg").to_vec(),
        ))
    });
    static DOCUMENT: LazyLock<Arc<Image>> = LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Svg,
            include_bytes!("../../public/scenario-cases/file.svg").to_vec(),
        ))
    });
    let image = if markdown { &*MARKDOWN } else { &*DOCUMENT };
    img(image.clone()).size(px(40.)).flex_shrink_0()
}

fn number(index: usize, active: bool, cx: &App) -> Div {
    let c = Colors::get(cx);
    h_flex()
        .justify_center()
        .flex_shrink_0()
        .size(px(21.))
        .rounded(px(4.))
        .bg(if active { covers::accent(c) } else { c.muted })
        .text_color(if active { c.background } else { c.foreground })
        .child((index + 1).to_string())
}

fn tab((step, active, index): (bool, bool, usize), (group, markdown): (&Group, bool), cx: &App) -> Button {
    let c = Colors::get(cx);
    let key = if step { "case-step" } else { "case-file" };
    Button::new((key, index))
        .role(Role::Tab)
        .aria_selected(active)
        .track_focus(&group.focus)
        .tab_stop(active)
        .accessibility_label(group.title.clone())
        .cursor_pointer()
        .flex_shrink_0()
        .justify_start()
        .gap(px(10.))
        .px(px(20.))
        .border_1()
        .border_color(if active { covers::accent(c) } else { c.border })
        .rounded(px(16.))
        .line_height(px(20.))
        .text_color(c.foreground)
        .hover(move |s| s.bg(c.muted.opacity(0.5)))
        .focus_visible(move |s| s.shadow(covers::focus(c)))
        .when(step, |b| {
            b.h(px(46.))
                .min_w(px(122.))
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .when(active, |s| s.text_color(covers::accent(c)))
                .child(number(index, active, cx))
        })
        .when(!step, |b| {
            b.min_h(px(71.))
                .py(px(16.))
                .w(px(278.))
                .text_size(px(15.))
                .font_weight(FontWeight::BOLD)
                .child(file_icon(markdown))
        })
        .child(div().min_w_0().whitespace_normal().child(group.title.clone()))
}

fn adjacent(key: &str, index: usize, count: usize) -> Option<usize> {
    match key {
        "right" => Some((index + 1) % count),
        "left" => Some((index + count - 1) % count),
        "home" => Some(0),
        "end" => Some(count - 1),
        _ => None,
    }
}

fn step_arrow(cx: &App) -> impl IntoElement {
    svg()
        .data(include_bytes!("../../public/scenario-cases/step-arrow.svg").as_slice())
        .w(px(23.))
        .h(px(6.))
        .text_color(Colors::get(cx).muted_fg)
}

impl Cases {
    pub(super) fn choices(
        &self,
        (step, compact): (bool, bool),
        detail: &ScenarioCaseDetail,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let choices = if step { &self.assets.steps } else { &self.assets.files };
        let id = if step { "case-steps" } else { "case-files" };
        let count = choices.groups.len();
        let gap = if compact {
            10.
        } else if step {
            45.
        } else {
            30.
        };
        let mut row = h_flex()
            .id(id)
            .role(Role::TabList)
            .flex_shrink_0()
            .aria_label(if step { "案例步骤" } else { "案例成果" })
            .track_scroll(&choices.scroll)
            .overflow_x_scroll()
            .p(px(3.))
            .mx(px(-3.))
            .gap(px(if step { 12. } else { 20. }))
            .mb(px(gap - 3.));
        for (index, group) in choices.groups.iter().enumerate() {
            let markdown = detail.assets[group.members[0]].kind == "markdown";
            let button = tab((step, choices.index == index, index), (group, markdown), cx)
                .on_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
                    let Some(next) = adjacent(&e.keystroke.key, index, count) else { return };
                    cx.stop_propagation();
                    w.prevent_default();
                    s.choose((step, next), w, cx);
                }))
                .on_click(cx.listener(move |s, _, w, cx| s.choose((step, index), w, cx)));
            let cell = h_flex()
                .flex_shrink_0()
                .gap(px(12.))
                .when(step && index > 0, |v| v.child(step_arrow(cx)))
                .child(button);
            row = row.child(cell);
        }
        row
    }
}
