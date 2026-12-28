use super::*;
use crate::artifact_thumbnail::scenario_cover;

const SMALL_COVERS: [(&str, &str); 3] =
    [("survey.png", "cyan"), ("entry-yellow.png", "yellow"), ("stationery.png", "peach")];

pub(super) fn entry(size: WelcomeSize, w: &mut Window, cx: &mut App) -> Button {
    let c = Colors::get(cx);
    let mut stack = h_flex().w(px(35.)).h(px(18.)).flex_shrink_0();
    for (index, (name, tone)) in SMALL_COVERS.into_iter().enumerate() {
        stack = stack.child(
            div()
                .relative()
                .size(px(18.))
                .flex_shrink_0()
                .when(index > 0, |s| s.ml(px(-9.)))
                .rounded(px(4.))
                .overflow_hidden()
                .border_1()
                .border_color(white())
                .child(scenario_cover((name, true), w, cx))
                .child(tint(tone)),
        );
    }
    Button::new("scenario-cases")
        .accessibility_label("查看相关案例")
        .cursor_pointer()
        .w(px(143.))
        .h(px(size.vh(4., 24., 29.)))
        .gap(px(3.))
        .rounded(px(8.))
        .text_size(px(13.))
        .text_color(accent(c))
        .bg(c.primary.opacity(0.05))
        .hover(move |s| s.bg(c.primary.opacity(0.12)))
        .active(move |s| s.bg(c.primary.opacity(0.18)))
        .focus_visible(move |s| s.shadow(focus(c)))
        .child(stack)
        .child("查看相关案例")
        .child(
            icon(include_bytes!("../../public/scenario-cases/chevron.svg"), 7.79409)
                .transform(Transformation::scale(Size { width: -1., height: 1. })),
        )
}

pub(super) fn focus(c: Colors) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), c.primary.opacity(0.65)).spread_radius(px(2.))]
}

pub(super) fn accent(c: Colors) -> Hsla {
    if c.dark {
        c.primary_text()
    } else {
        rgb(0x2656f6).into()
    }
}

fn file(key: &str) -> Option<&'static str> {
    match key {
        "stationery" => Some("stationery.png"),
        "survey" => Some("survey.png"),
        "ceramics" => Some("ceramics.png"),
        "quotation" => Some("entry-yellow.png"),
        _ => None,
    }
}

fn tint(tone: &str) -> Div {
    const MIDDLE: f32 = 0.41013;
    const END: f32 = 0.70711;
    const MID_ALPHA: f32 = 0.48;
    const TOP_ALPHA: f32 = (0.90 - MID_ALPHA) / (1. - MID_ALPHA);
    let (mid, end) = match tone {
        "peach" => (0xffe9e2, 0xffcdbf),
        "purple" => (0xf0e9ff, 0xd9c8ff),
        "cyan" => (0xddf8ff, 0xaeeaff),
        "yellow" => (0xfff1c9, 0xffd98a),
        _ => (0xe5f2ff, 0xbddfff),
    };
    let angle = if tone == "yellow" { 135. } else { 151.78 };
    // GPUI 每层支持两个色标。先画中段到末端，再叠加渐隐的白色高光。
    let base = linear_gradient(
        angle,
        linear_color_stop(Hsla::from(rgb(mid)).opacity(MID_ALPHA), MIDDLE),
        linear_color_stop(Hsla::from(rgb(end)).opacity(0.40), END),
    );
    let light = linear_gradient(
        angle,
        linear_color_stop(white().opacity(TOP_ALPHA), 0.),
        linear_color_stop(white().opacity(0.), MIDDLE),
    );
    div().absolute().inset_0().size_full().bg(base).child(div().size_full().bg(light))
}

fn tag(label: &str) -> Div {
    div()
        .min_w_0()
        .rounded(px(8.))
        .px(px(10.))
        .py(px(2.))
        .border_1()
        .border_color(white().opacity(0.5))
        .bg(white().opacity(0.88))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(rgb(0x53647c))
        .truncate()
        .child(label.to_owned())
}

fn footer(item: &ScenarioCase) -> Div {
    h_flex()
        .w_full()
        .mt_auto()
        .justify_between()
        .gap_1()
        .when(item.tag_at_footer && !item.tag.is_empty(), |row| row.child(tag(&item.tag)))
        .child(
            div()
                .flex_shrink_0()
                .px(px(12.))
                .py(px(6.))
                .rounded_full()
                .bg(rgb(0x111827))
                .text_color(white())
                .text_size(px(13.))
                .line_height(px(16.))
                .font_weight(FontWeight::BOLD)
                .child("立即查看"),
        )
}

impl Cases {
    pub(super) fn list(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let width = w.viewport_size().width;
        let columns = if width <= px(480.) {
            1
        } else if width <= px(740.) {
            2
        } else {
            3
        };
        let mut grid = div().grid().grid_cols(columns).gap(px(17.)).p(px(3.)).w_full();
        for (index, (item, focus)) in self.items.iter().enumerate() {
            let card = cover(item, (index, focus), (w, cx))
                .on_click(cx.listener(move |s, _, w, cx| s.select(index, w, cx)));
            grid = grid.child(card);
        }
        v_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .gap(px(21.))
            .child(
                div()
                    .pr_9()
                    .text_size(px(if columns == 1 { 20. } else { 24. }))
                    .line_height(px(34.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .id("case-list")
                    .min_h_0()
                    .flex_1()
                    .mx(px(-3.))
                    .track_scroll(&self.list_scroll)
                    .overflow_y_scroll()
                    .child(grid),
            )
    }
}

fn cover(
    item: &ScenarioCase,
    (index, handle): (usize, &FocusHandle),
    (w, cx): (&mut Window, &mut App),
) -> Button {
    let c = Colors::get(cx);
    Button::new(("scenario-case", index))
        .track_focus(handle)
        .accessibility_label(format!("查看案例：{}", item.title))
        .relative()
        .flex_col()
        .items_start()
        .justify_start()
        .min_w_0()
        .min_h(px(154.))
        .py(px(16.))
        .px(px(19.))
        .gap(px(10.))
        .rounded(px(16.))
        .overflow_hidden()
        .cursor_pointer()
        .bg(rgb(0xf2f6fb))
        .text_color(rgb(0x111827))
        .border_1()
        .border_color(rgba(0xeceef3cc))
        .shadow(vec![BoxShadow::new(px(0.), px(2.), black().opacity(0.04)).blur_radius(px(8.))])
        .hover(move |s| s.border_color(c.primary.opacity(0.65)))
        .focus_visible(move |s| s.shadow(focus(c)))
        .when_some(file(&item.cover_key), |v, path| {
            v.child(div().absolute().inset_0().size_full().child(scenario_cover((path, false), w, cx)))
        })
        .child(tint(&item.cover_tone))
        .child(
            div()
                .relative()
                .w_full()
                .whitespace_normal()
                .text_size(px(15.))
                .line_height(px(20.))
                .font_weight(FontWeight::BOLD)
                .child(item.title.clone()),
        )
        .when(!item.tag_at_footer && !item.tag.is_empty(), |s| s.child(tag(&item.tag)))
        .child(footer(item))
}
