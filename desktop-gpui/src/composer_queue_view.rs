use super::*;
#[derive(Clone)]
struct Drag {
    chat: i32,
    ids: std::rc::Rc<Vec<String>>,
    id: String,
}
impl Render for Drag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().bg(Colors::get(cx).panel).p_2().rounded_md().text_xs().child("调整消息顺序")
    }
}
fn button(id: (&'static str, usize), title: &'static str, icon: IconName) -> Button {
    Button::new(id)
        .ghost()
        .size_5()
        .rounded(px(4.))
        .tooltip(title)
        .accessibility_label(title)
        .icon(Icon::from(icon).size_3())
}
impl Workspace {
    pub(crate) fn queue_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let chat = self.tab_id()?;
        let q = &self.delivery.queue;
        if q.items.is_empty() && q.editor.is_none() {
            return None;
        }
        let ids = std::rc::Rc::new(q.ids());
        let mut list = v_flex().id("conversation-queue").max_h(rems(9.)).overflow_y_scroll().mx_4().gap_1().py_1();
        if let Some(edit) = q.editor.as_ref().filter(|e| !q.items.iter().any(|item| e.matches(item))) {
            list = list.child(
                v_flex()
                    .gap_1()
                    .p_1()
                    .text_xs()
                    .child("排队消息已变化，无法保存。请复制草稿后关闭。")
                    .child(Textarea::new(&edit.input).aria_label("未保存的排队消息"))
                    .child(
                        Button::new("dismiss-queue-draft")
                            .outline()
                            .h_7()
                            .label("关闭草稿")
                            .disabled(q.busy.is_some())
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.delivery.queue.editor = None;
                                s.delivery.queue.error = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        for (i, item) in q.items.iter().enumerate() {
            let drag = Drag { chat, ids: ids.clone(), id: item.id.clone() };
            list = list.child(self.queue_row((i, item), drag, cx));
        }
        Some(
            list.children(
                q.error.as_ref().map(|e| div().text_xs().text_color(Colors::get(cx).danger()).child(e.clone())),
            )
            .into_any_element(),
        )
    }
    fn queue_row(&self, (i, item): (usize, &Item), drag: Drag, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let q = &self.delivery.queue;
        let editing = q.editor.as_ref().filter(|e| e.matches(item));
        let disabled = q.busy.is_some() || self.connection.is_none();
        let movable = !disabled && !item.locked && q.editor.is_none() && drag.ids.len() > 1;
        let target = item.id.clone();
        let grip = div()
            .id(("queue-grip", i))
            .child(Icon::from(IconName::GripVertical).size_3().text_color(c.muted_fg.opacity(0.6)))
            .when(movable, |v| v.cursor(CursorStyle::OpenHand).on_drag(drag, |d, _, _, cx| cx.new(|_| d.clone())));
        let row = h_flex()
            .id(("queue-row", i))
            .min_w_0()
            .flex_shrink_0()
            .gap_1()
            .px_1p5()
            .py_1()
            .rounded(px(6.))
            .border_1()
            .border_color(c.border.opacity(0.7))
            .bg(c.muted.opacity(0.4))
            .text_size(px(10.))
            .child(grip)
            .child(div().text_color(c.muted_fg).child(format!("#{}", i + 1)))
            .when(movable, |v| v.on_drop(cx.listener(move |s, d: &Drag, _, cx| s.drop_queued(d, &target, cx))));
        if let Some(edit) = editing {
            let id = edit.id.clone();
            let input = &edit.input;
            let value = input.read(cx).value();
            return row
                .bg(c.primary.opacity(0.05))
                .border_color(c.primary.opacity(0.5))
                .child(
                    div().min_w_0().flex_1().child(Textarea::new(input).aria_label("编辑排队消息").disabled(disabled)),
                )
                .child(
                    button(("queue-save", i), "保存修改", IconName::Check)
                        .disabled(disabled || value.trim().is_empty() || value.as_str() == item.text)
                        .on_click(cx.listener(move |s, _, _, cx| s.save_queued(&id, cx))),
                )
                .child(button(("queue-cancel", i), "取消修改", IconName::X).disabled(q.busy.is_some()).on_click(
                    cx.listener(|s, _, _, cx| {
                        s.delivery.queue.editor = None;
                        s.delivery.queue.error = None;
                        cx.notify();
                    }),
                ));
        }
        row.child(div().flex_1().min_w_0().truncate().child(item.text.clone())).child(self.queue_actions(
            (i, item),
            disabled || q.editor.is_some(),
            cx,
        ))
    }
    fn queue_actions(&self, (i, item): (usize, &Item), disabled: bool, cx: &Context<Self>) -> Div {
        if item.locked {
            return h_flex().child("发送中…");
        }
        let id = item.id.clone();
        let edit = id.clone();
        let remove = id.clone();
        let send = if item.failed {
            button(("queue-retry", i), "重试发送", IconName::RotateCcw)
        } else {
            button(("queue-now", i), "立即发送", IconName::ArrowUp).w_auto().px_1().text_size(px(10.)).label("立即发送")
        };
        let failed = item.failed;
        h_flex()
            .gap_1()
            .child(send.text_color(Colors::get(cx).primary).disabled(disabled || self.followup_blocked()).on_click(
                cx.listener(move |s, _, _, cx| {
                    if failed {
                        s.queue_call("retry_agent_input", json!({"messageId":id}), cx);
                    } else {
                        s.queue_call("revise_agent_input", json!({"messageId":id,"change":{"action":"send_now"}}), cx);
                    }
                }),
            ))
            .when(item.editable, |v| {
                v.child(
                    button(("queue-edit", i), "编辑排队消息", IconName::Pencil)
                        .disabled(disabled)
                        .on_click(cx.listener(move |s, _, w, cx| s.edit_queued(&edit, w, cx))),
                )
            })
            .child(button(("queue-remove", i), "移除排队消息", IconName::X).disabled(disabled).on_click(
                cx.listener(move |s, _, _, cx| s.queue_call("delete_agent_input", json!({"messageId":remove}), cx)),
            ))
    }
    fn drop_queued(&mut self, d: &Drag, target: &str, cx: &mut Context<Self>) {
        let mut ids = self.delivery.queue.ids();
        if !self.active(d.chat) || ids != *d.ids || self.delivery.queue.editor.is_some() {
            return;
        }
        let Some(from) = ids.iter().position(|v| v == &d.id) else { return };
        let Some(to) = ids.iter().position(|v| v == target) else { return };
        if from == to {
            return;
        }
        let item = ids.remove(from);
        ids.insert(to, item);
        self.queue_call("reorder_agent_inputs", json!({"orderedIds":ids}), cx);
    }
    fn edit_queued(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let q = &mut self.delivery.queue;
        let Some(item) = q.items.iter().find(|i| i.id == id && i.editable && !i.locked) else { return };
        let input = cx.new(|cx| TextareaState::new(w, cx).default_value(item.text.clone()).auto_grow(1, 4));
        cx.subscribe(&input, |_, _, _: &gpui_kit::component::input::InputEvent, cx| cx.notify()).detach();
        q.editor = Some(Edit { id: id.into(), original: item.text.clone(), input });
        cx.notify();
    }
    fn save_queued(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(edit) = &self.delivery.queue.editor else { return };
        let value = edit.input.read(cx).value();
        if id != edit.id || value.trim().is_empty() || value.as_str() == edit.original {
            return;
        }
        let payload = json!({"display_text":value.as_str(),"blocks":[{"type":"text","text":value.as_str()}]});
        self.queue_call("revise_agent_input", json!({"messageId":id,"change":{"action":"edit","payload":payload}}), cx);
    }
}
