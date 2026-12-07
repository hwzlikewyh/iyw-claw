use super::*;

impl Details {
    pub(super) fn metadata(&self, cx: &Context<Self>) -> Div {
        let read = |key: &str| {
            self.summary[key]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("—")
                .to_owned()
        };
        let local = |key: &str| {
            let raw = read(key);
            crate::relative_time::local_date_text(&raw, "%Y年%-m月%-d日 %H:%M").unwrap_or(raw)
        };
        let id = self.summary["id"].to_string();
        let parent = self.summary["parent_id"].as_i64();
        let grid = div()
            .grid()
            .grid_cols(2)
            .gap_x_5()
            .gap_y_3()
            .child(self.copy_field((0, "会话 ID", id), cx))
            .child(field("Git 分支", read("git_branch"), cx))
            .child(field("创建时间", local("created_at"), cx))
            .child(field("更新时间", local("updated_at"), cx))
            .children(parent.map(|p| field("父会话", p.to_string(), cx)));
        let external = self.summary["external_id"]
            .as_str()
            .filter(|id| !id.is_empty());
        v_flex().pt_4().gap_3().child(grid).child(match external {
            Some(id) => self.copy_field((1, "扩展 ID", id.into()), cx),
            None => field("扩展 ID", "—".to_owned(), cx),
        })
    }
    fn copy_field(
        &self,
        (index, label, value): (usize, &'static str, String),
        cx: &Context<Self>,
    ) -> Div {
        let copied = self.copied[index].is_some();
        let action = format!("复制{label}");
        let button = Button::new(("copy-session-identifier", index))
            .ghost()
            .size(px(20.))
            .flex_shrink_0()
            .p_0()
            .accessibility_label(action.clone())
            .tooltip(if copied {
                format!("已复制{label}")
            } else {
                action
            })
            .child(
                Icon::from(if copied {
                    IconName::Check
                } else {
                    IconName::Copy
                })
                .size(px(12.))
                .text_color(if copied {
                    rgb(0x009966).into()
                } else {
                    Colors::get(cx).muted_fg
                }),
            );
        let content = h_flex()
            .items_start()
            .gap_1()
            .child(
                div()
                    .min_w_0()
                    .font_family("monospace")
                    .child(value.clone()),
            )
            .child(button.on_click(cx.listener(move |s, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                s.copied[index] = Some(cx.spawn(async move |view, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(1500))
                        .await;
                    let _ = view.update(cx, |s, cx| {
                        s.copied[index] = None;
                        cx.notify();
                    });
                }));
                cx.notify();
            })));
        field(label, content, cx)
    }
}
fn field(label: &'static str, value: impl IntoElement, cx: &App) -> Div {
    v_flex()
        .min_w_0()
        .gap_1()
        .text_xs()
        .line_height(rems(1.25))
        .child(
            div()
                .line_height(rems(1.))
                .text_color(Colors::get(cx).muted_fg)
                .child(label),
        )
        .child(value)
}
