use super::*;
use crate::workspace_settings::shortcuts::Dispatch;
use gpui_kit::component::input::{Escape, InputEvent};
#[derive(Clone)]
struct Drag {
    chat: i32,
    local: bool,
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
        let staged = self.local_items();
        if q.items.is_empty() && staged.is_empty() && q.editor.is_none() {
            return None;
        }
        let ids = std::rc::Rc::new(q.ids());
        let local_ids = std::rc::Rc::new(staged.iter().map(|item| item.id.clone()).collect::<Vec<_>>());
        let entries = q.items.iter().chain(&staged);
        let mut list = v_flex().id("conversation-queue").max_h(rems(7.)).overflow_y_scroll().mx_4().gap(px(2.)).pb_1();
        if let Some(hint) = self.staged_hint() {
            list = list.child(div().px_1().pb_1().text_xs().text_color(Colors::get(cx).muted_fg).child(hint));
        }
        if let Some(edit) = q.editor.as_ref().filter(|e| !entries.clone().any(|item| e.matches(item))) {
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
                            .on_click(cx.listener(|s, _, w, cx| s.cancel_queued(w, cx))),
                    ),
            );
        }
        for (i, item) in entries.enumerate() {
            let ids = if item.local { local_ids.clone() } else { ids.clone() };
            let drag = Drag { chat, local: item.local, ids, id: item.id.clone() };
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
        let disabled = q.busy.is_some() || !item.local && self.connection.is_none()
            || item.local && self.delivery.dispatching(self.tab_id());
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
            return row
                .bg(c.primary.opacity(0.05))
                .border_color(c.primary.opacity(0.5))
                .child(
                    div().min_w_0().flex_1()
                        .key_context("NativeComposer")
                        .capture_action(cx.listener(|s, _: &Escape, w, cx| s.queue_key("cancel", w, cx)))
                        .on_action(cx.listener(|s, key: &Dispatch, w, cx| s.queue_key(&key.id, w, cx)))
                        .child(Textarea::new(input).aria_label("编辑排队消息").disabled(disabled)),
                )
                .child(
                    button(("queue-save", i), "保存修改", IconName::Check)
                        .disabled(disabled || !edit.can_save(cx))
                        .on_click(cx.listener(move |s, _, w, cx| s.save_queued(&id, w, cx))),
                )
                .child(button(("queue-cancel", i), "取消修改", IconName::X).disabled(q.busy.is_some()).on_click(
                    cx.listener(|s, _, w, cx| s.cancel_queued(w, cx)),
                ));
        }
        row.child(div().flex_1().min_w_0().truncate().text_color(c.foreground.opacity(0.8)).child(item.text.clone()))
            .children(item.progress)
            .child(self.queue_actions(
            (i, item),
            disabled || q.editor.is_some(),
            cx,
        ))
    }
    fn queue_actions(&self, (i, item): (usize, &Item), disabled: bool, cx: &Context<Self>) -> Div {
        if item.locked {
            return h_flex().when(item.progress.is_none(), |row| row.child("发送中…"));
        }
        let id = item.id.clone();
        let edit = id.clone();
        let remove = id.clone();
        let send = if item.failed {
            button(("queue-retry", i), "重试发送", IconName::RotateCcw).w_auto().px_1().text_size(px(10.)).label("重试")
        } else {
            button(("queue-now", i), "立即发送", IconName::ArrowUp).w_auto().px_1().text_size(px(10.)).label("立即发送")
        };
        let failed = item.failed;
        let local = item.local;
        h_flex()
            .gap_1()
            .when(item.progress.is_none(), |row| row.child(send.text_color(Colors::get(cx).primary).disabled(disabled || self.followup_blocked()).on_click(
                cx.listener(move |s, _, _, cx| {
                    if local {
                        s.change_staged(&id, local::Change::Send, cx);
                    } else if failed {
                        s.queue_call("retry_agent_input", json!({"messageId":id}), cx);
                    } else {
                        s.queue_call("revise_agent_input", json!({"messageId":id,"change":{"action":"send_now"}}), cx);
                    }
                }),
            )))
            .when(item.editable, |v| {
                v.child(
                    button(("queue-edit", i), "编辑排队消息", IconName::Pencil)
                        .disabled(disabled)
                        .on_click(cx.listener(move |s, _, w, cx| s.edit_queued((&edit, local), w, cx))),
                )
            })
            .child(button(("queue-remove", i), "移除排队消息", IconName::X).disabled(disabled).on_click(
                cx.listener(move |s, _, _, cx| {
                    if local { s.change_staged(&remove, local::Change::Delete, cx); }
                    else { s.queue_call("delete_agent_input", json!({"messageId":remove}), cx); }
                }),
            ))
    }
    fn drop_queued(&mut self, d: &Drag, target: &str, cx: &mut Context<Self>) {
        let mut ids = if d.local { self.local_items().into_iter().map(|i| i.id).collect() } else { self.delivery.queue.ids() };
        if !self.active(d.chat) || ids != *d.ids || self.delivery.queue.editor.is_some() {
            return;
        }
        let Some(from) = ids.iter().position(|v| v == &d.id) else { return };
        let Some(to) = ids.iter().position(|v| v == target) else { return };
        if from == to {
            return;
        }
        if d.local { return self.change_staged(&d.id, local::Change::Move(to), cx); }
        let item = ids.remove(from);
        ids.insert(to, item);
        self.queue_call("reorder_agent_inputs", json!({"orderedIds":ids}), cx);
    }
    fn edit_queued(&mut self, (id, local): (&str, bool), w: &mut Window, cx: &mut Context<Self>) {
        let staged = self.local_items();
        let q = &mut self.delivery.queue;
        if q.editor.is_some() || q.busy.is_some() { return; }
        let items = if local { &staged } else { &q.items };
        let Some(item) = items.iter().find(|i| i.id == id && i.editable && !i.locked) else { return };
        let input = cx.new(|cx| TextareaState::new(w, cx).default_value(item.text.clone()).auto_grow(1, 4));
        input.update(cx, |field, cx| {
            let end = field.text().len();
            field.set_selected_range(end..end, cx);
            field.focus(w, cx);
        });
        let mut save_enabled = false;
        cx.subscribe(&input, move |s, _, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) { return; }
            let enabled = s.delivery.queue.editor.as_ref().is_some_and(|edit| edit.can_save(cx));
            if enabled != save_enabled {
                save_enabled = enabled;
                cx.notify();
            }
        }).detach();
        q.error = None;
        q.editor = Some(Edit { id: id.into(), local, original: item.text.clone(), input, window: w.window_handle() });
        cx.notify();
    }
    fn cancel_queued(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let q = &mut self.delivery.queue;
        if q.busy.is_some() || q.editor.take().is_none() { return; }
        q.error = None;
        self.draft.update(cx, |field, cx| field.focus(w, cx));
        cx.notify();
    }

    fn queue_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.delivery.queue.editor else { return };
        if !matches!(key, "cancel" | "send_message" | "newline_in_message") {
            cx.propagate();
            return;
        }
        if self.delivery.queue.busy.is_some() || edit.input.read(cx).is_composing() || !edit.input.read(cx).is_editable() {
            cx.stop_propagation();
            return;
        }
        let id = edit.id.clone();
        match key {
            "cancel" => self.cancel_queued(w, cx),
            "send_message" => self.save_queued(&id, w, cx),
            _ => crate::composer_field::newline(&edit.input, w, cx),
        }
        w.prevent_default();
        cx.stop_propagation();
    }

    fn save_queued(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.delivery.queue.editor else { return };
        if id != edit.id || self.delivery.queue.busy.is_some() || !edit.can_save(cx) || edit.input.read(cx).is_composing() {
            return;
        }
        let value = edit.input.read(cx).value();
        if edit.local {
            self.change_staged(id, local::Change::Edit(value.to_string()), cx);
            if self.delivery.queue.editor.is_none() {
                self.draft.update(cx, |field, cx| field.focus(w, cx));
            }
            return;
        }
        edit.input.update(cx, |field, cx| field.focus(w, cx));
        let payload = json!({"display_text":value.as_str(),"blocks":[{"type":"text","text":value.as_str()}]});
        self.queue_call("revise_agent_input", json!({"messageId":id,"change":{"action":"edit","payload":payload}}), cx);
    }
}
