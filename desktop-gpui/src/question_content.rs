use super::*;
impl Render for Question {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let (locked, failed) = self.flags(cx);
        let visible = self.visible(cx);
        if visible.is_empty() {
            return div();
        }
        self.active = self.active.min(visible.len() - 1);
        let height = f32::from(w.viewport_size().height);
        let card = v_flex()
            .min_h_0()
            .max_h(px((height * 0.7).min(height - 272.).max(160.)))
            .overflow_hidden()
            .mb_2()
            .w_full()
            .min_w_0()
            .border_1()
            .border_color(c.border)
            .rounded(px(10.))
            .bg(c.panel)
            .shadow_sm();
        if self.deferred {
            return self.deferred_view(card, locked, cx);
        }
        let body = self.body(&visible, locked, w, cx);
        card.child(self.header(&visible, c, cx))
            .when(visible.len() > 1 && !self.review, |v| {
                v.child(self.navigation(&visible, locked, cx))
            })
            .child(
                div()
                    .id("question-content")
                    .min_h_0()
                    .flex_1()
                    .overflow_y_scroll()
                    .px_4()
                    .pb_4()
                    .child(body),
            )
            .child(self.footer(visible.len(), locked, failed, cx))
    }
}

impl Question {
    fn body(&self, visible: &[usize], locked: bool, w: &Window, cx: &Context<Self>) -> Div {
        let width = f32::from(w.viewport_size().width)
            - self.owner.upgrade().map_or(0., |owner| {
                let s = owner.read(cx);
                if s.panes.secondary || crate::sidebar::narrow(w) {
                    0.
                } else if s.home.collapsed {
                    crate::sidebar::RAIL_WIDTH
                } else {
                    s.home.shown_width(w)
                }
            })
            - 32.;
        let columns = if !self.steps && !self.review && width >= 512. {
            2
        } else {
            1
        };
        let c = Colors::get(cx);
        let mut body = div().grid().grid_cols(columns).gap_4();
        let mut group = None;
        let current_root = self.root_field(visible[self.active]);
        for (n, &i) in visible.iter().enumerate() {
            if self.review {
                body = body.child(self.review_row(i, n, locked, cx));
                continue;
            }
            if self.root_field(i) != i || (self.steps && i != current_root) {
                continue;
            }
            let next = self.fields[i]
                .spec
                .ui
                .as_ref()
                .and_then(|u| u.group.as_deref());
            if next.is_some() && next != group {
                body = body.child(
                    div()
                        .col_span(columns)
                        .border_t_1()
                        .border_color(c.border.opacity(0.6))
                        .pt_3()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(text(next.unwrap_or_default().to_owned())),
                );
            }
            group = next;
            let compact = matches!(
                self.fields[i].spec.control(),
                "text" | "number" | "date" | "select" | "combobox" | "password"
            );
            body = body.child(
                div()
                    .min_w_0()
                    .col_span(if compact { 1 } else { columns })
                    .child(self.field_ui(i, locked, cx)),
            );
        }
        body
    }
    fn inline_parent(&self, i: usize) -> Option<usize> {
        let when = self.fields[i].spec.ui.as_ref()?.when.as_ref()?;
        self.fields[..i].iter().position(|f| {
            f.spec.id == when.question_id
                && matches!(f.spec.control(), "radio" | "checkbox")
                && f.spec.options.iter().any(|o| o.label == when.equals)
        })
    }
    fn root_field(&self, mut i: usize) -> usize {
        while let Some(parent) = self.inline_parent(i) {
            i = parent;
        }
        i
    }
    pub(super) fn inline_children(&self, parent: usize, label: &str, cx: &App) -> Vec<usize> {
        self.visible(cx)
            .into_iter()
            .filter(|&i| {
                self.inline_parent(i) == Some(parent)
                    && self.fields[i]
                        .spec
                        .ui
                        .as_ref()
                        .and_then(|ui| ui.when.as_ref())
                        .is_some_and(|when| when.equals == label)
            })
            .collect()
    }
    fn deferred_view(&self, card: Div, locked: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        card.p_3().child(
            h_flex()
                .gap_2()
                .child(
                    v_flex().flex_1().child(text("填写内容已暂存")).child(
                        div()
                            .text_xs()
                            .text_color(c.muted_fg)
                            .child(text("已填内容保留在当前问答中，Agent 正在等待回答。")),
                    ),
                )
                .child(
                    button("question-resume", "继续填写", c)
                        .disabled(locked)
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.deferred = false;
                            cx.notify();
                        })),
                ),
        )
    }
}
