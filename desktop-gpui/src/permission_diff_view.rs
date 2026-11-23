use super::{
    diff::{File, Row},
    *,
};
use gpui_kit::base::Button;

const INITIAL_ROWS: usize = 500;
pub(super) struct DiffView {
    files: Vec<File>,
    expanded: std::collections::HashSet<usize>,
}
pub(super) fn render(
    files: Vec<File>,
    key: String,
    w: &mut Window,
    cx: &mut App,
) -> Entity<DiffView> {
    w.use_keyed_state(SharedString::from(key), cx, |_, _| DiffView {
        files,
        expanded: Default::default(),
    })
}
impl Render for DiffView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex().gap_3().children(
            self.files
                .iter()
                .enumerate()
                .map(|(i, file)| self.file(i, file, cx)),
        )
    }
}
impl DiffView {
    fn file(&self, i: usize, file: &File, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let added = file.rows.iter().filter(|r| r.sign == '+').count();
        let removed = file.rows.iter().filter(|r| r.sign == '-').count();
        let new_file = file.mode == "WRITE" && removed == 0;
        let limit = if self.expanded.contains(&i) {
            file.rows.len()
        } else {
            INITIAL_ROWS
        };
        let header = file_header(file, (added, removed, new_file), c);
        let rows = div()
            .id(("permission-diff-scroll", i))
            .overflow_scroll()
            .min_h_0()
            .flex_1()
            .children(
                file.rows
                    .iter()
                    .take(limit)
                    .map(|row| row_view(row, new_file, c)),
            );
        v_flex()
            .max_h(px(420.))
            .min_h_0()
            .rounded(px(10.))
            .border_1()
            .border_color(c.border)
            .bg(c.background)
            .overflow_hidden()
            .child(header)
            .child(rows)
            .when(file.rows.len() > limit, |v| {
                v.child(
                    Button::new(("permission-diff-expand", i))
                        .accessibility_label("显示其余差异行")
                        .px_3()
                        .py_1()
                        .text_size(px(11.))
                        .text_color(c.muted_fg)
                        .border_t_1()
                        .border_color(c.border)
                        .child(text(format!("显示剩余 {} 行", file.rows.len() - limit)))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.expanded.insert(i);
                            cx.notify();
                        })),
                )
            })
    }
}
fn row_view(row: &Row, new_file: bool, c: Colors) -> Div {
    if row.sign == '@' {
        return div()
            .px_3()
            .py(px(2.))
            .border_y_1()
            .border_color(c.border.opacity(0.5))
            .bg(c.muted.opacity(0.3))
            .text_size(px(11.))
            .font_family("Consolas")
            .text_color(c.muted_fg.opacity(0.6))
            .child(text(row.text.clone()));
    }
    let mut line = h_flex()
        .font_family("Consolas")
        .text_size(px(12.))
        .line_height(px(20.))
        .min_h(px(20.))
        .min_w_full();
    if row.sign == '+' {
        line = line
            .bg(rgb(0x22c55e).opacity(0.1))
            .text_color(rgb(if c.dark { 0x86efac } else { 0x14532d }));
    }
    if row.sign == '-' {
        line = line
            .bg(rgb(0xef4444).opacity(0.1))
            .text_color(rgb(if c.dark { 0xfca5a5 } else { 0x7f1d1d }));
    }
    if !new_file {
        line = line.child(number(row.old, c));
    }
    line = line.child(number(row.new, c));
    if !new_file {
        line = line.child(
            div()
                .w(px(16.))
                .flex_shrink_0()
                .text_center()
                .child(row.sign.to_string()),
        );
    }
    line.child(
        div()
            .flex_shrink_0()
            .pr_3()
            .whitespace_nowrap()
            .child(text(row.text.clone())),
    )
}
fn number(n: Option<usize>, c: Colors) -> Div {
    div()
        .w(px(56.))
        .flex_shrink_0()
        .pr_1()
        .text_right()
        .text_color(c.muted_fg.opacity(0.4))
        .child(n.map(|n| n.to_string()).unwrap_or_default())
}

fn file_header(file: &File, (added, removed, new_file): (usize, usize, bool), c: Colors) -> Div {
    let header = h_flex()
        .flex_shrink_0()
        .gap_2()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(c.border)
        .bg(c.muted.opacity(0.4))
        .text_size(px(11.))
        .child(
            div()
                .px(px(6.))
                .py(px(2.))
                .rounded(px(4.))
                .border_1()
                .border_color(c.border)
                .text_size(px(10.))
                .child(file.mode),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_family("Consolas")
                .child(text(file.path.clone())),
        );
    if new_file {
        header
    } else {
        header.child(
            h_flex()
                .gap_2()
                .child(div().text_color(rgb(0x15803d)).child(format!("+{added}")))
                .child(div().text_color(rgb(0xb91c1c)).child(format!("-{removed}"))),
        )
    }
}
