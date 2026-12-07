use super::*;
const CARDS: [(&str, IconName, &str, &str); 5] = [
    ("weixin", IconName::MessageCircle, "scan", "recommended"),
    ("wecom_ai_bot", IconName::Bot, "scan", "qrAvailable"),
    (
        "wecom_agent",
        IconName::Building2,
        "callback",
        "httpsRequired",
    ),
    ("lark", IconName::Bird, "scan", "qrAvailable"),
    ("dingtalk", IconName::RadioTower, "scan", "qrAvailable"),
];
impl Channels {
    pub(super) fn market(&self, w: &Window, cx: &Context<Self>) -> Div {
        let width = f32::from(w.viewport_size().width) - if w.viewport_size().width >= px(768.) {208.} else {0.};
        let wide = width >= 640.;
        let owner = cx.weak_entity();
        let mode = form::select(
            "channel-access-mode",
            label(&["market", "filters", self.mode]),
            cx,
        )
        .when(wide,|s|s.w(rems(12.))).when(!wide,|s|s.w_full())
        .dropdown_menu(move |mut menu, _, _| {
            for mode in ["all", "scan", "stream", "callback"] {
                let owner = owner.clone();
                menu = menu.item(
                    PopupMenuItem::new(label(&["market", "filters", mode])).on_click(
                        move |_, _, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                s.mode = mode;
                                cx.notify();
                            });
                        },
                    ),
                );
            }
            menu
        });
        let query = self.query.read(cx).value().trim().to_lowercase();
        let c = Colors::get(cx);
        let cards = CARDS
            .into_iter()
            .filter(|(kind, _, mode, _)| {
                (self.mode == "all" || self.mode == *mode)
                    && format!(
                        "{} {}",
                        label(&["market", "cards", kind, "name"]),
                        label(&["market", "cards", kind, "kind"])
                    )
                    .to_lowercase()
                    .contains(&query)
            })
            .map(|card| self.market_card(card, cx));
        v_flex()
            .gap_4()
            .child(
                div().flex().when(!wide,|v|v.flex_col())
                    .gap_2()
                    .child(
                        Input::new(&self.query)
                            .prefix(Icon::from(IconName::Search).size_4().text_color(c.muted_fg))
                            .bg(cx.theme().input.opacity(0.3))
                            .h_9()
                            .rounded(px(26.))
                            .flex_1()
                            .aria_label(label(&["market", "search"])),
                    )
                    .child(mode),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(if wide { 2 } else { 1 })
                    .gap_3()
                    .children(cards),
            )
            .child(
                div()
                    .text_xs()
                    .line_height(rems(1.))
                    .text_color(c.muted_fg)
                    .child(label(&["market", "footerNote"])),
            )
    }
    fn market_card(
        &self,
        (kind, icon, _mode, tag): (&'static str, IconName, &str, &str),
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let pending = self
            .channels
            .iter()
            .find(|row| row["channel_type"] == kind && draft(row));
        let header = h_flex()
            .items_start()
            .justify_between()
            .gap_3()
            .child(
                h_flex()
                    .items_start()
                    .gap_3()
                    .min_w_0()
                    .flex_1()
                    .child(
                        h_flex()
                            .size_9()
                            .flex_shrink_0()
                            .justify_center()
                            .rounded_md()
                            .border_1()
                            .border_color(c.border)
                            .bg(c.muted.opacity(0.4))
                            .child(Icon::from(icon).size_4()),
                    )
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(label(&["market", "cards", kind, "name"])),
                            )
                            .child(
                                form::status(&label(&["market", "cards", kind, "kind"]), false, cx)
                                    .mt_0p5()
                                    .text_xs(),
                            ),
                    ),
            )
            .child(
                div()
                    .px_2()
                    .border_1()
                    .border_color(c.border)
                    .rounded_full()
                    .text_size(rems(0.625))
                    .line_height(rems(1.25))
                    .child(label(&["market", "tags", tag])),
            );
        let actions =
            if let Some(row) = pending {
                let cfg = config(row);
                let stage = cfg["setup_state"].as_str().unwrap_or("pending_auth");
                let resume = row.clone();
                let discard = row.clone();
                h_flex()
                    .gap_2()
                    .child(
                        Button::new(SharedString::from(format!("continue-channel-{kind}")))
                            .primary()
                            .h_9()
                            .px_3()
                            .rounded(px(26.))
                            .text_sm()
                            .flex_1()
                            .label(
                                label(&["market", "continueDraft"])
                                    .replace("{stage}", &label(&["market", "states", stage])),
                            )
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.open_setup(kind.into(), Some(resume.clone()), w, cx)
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("abandon-channel-{kind}")))
                            .outline()
                            .size_9()
                            .rounded(px(26.))
                            .icon(IconName::Trash)
                            .accessibility_label(label(&["market", "abandonDraft"]))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.confirm_delete(discard.clone(), w, cx)
                            })),
                    )
            } else {
                h_flex().child(
                    Button::new(SharedString::from(format!("add-channel-{kind}")))
                        .primary()
                        .h_9()
                        .px_3()
                        .rounded(px(26.))
                        .text_sm()
                        .w_full()
                        .accessibility_label(label(&["market", "cards", kind, "action"]))
                        .label(label(&["market", "cards", kind, "action"]))
                        .on_click(
                            cx.listener(move |s, _, w, cx| s.open_setup(kind.into(), None, w, cx)),
                        ),
                )
            };
        v_flex()
            .min_h(rems(12.))
            .rounded_md()
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .p_4()
            .child(header)
            .child(
                form::status(&label(&["market", "cards", kind, "description"]), false, cx)
                    .mt_4()
                    .text_xs()
                    .line_height(rems(1.25)),
            )
            .child(div().flex_1())
            .child(actions.pt_4())
    }
}
