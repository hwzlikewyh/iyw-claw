use super::*;
use crate::workspace_settings::shortcuts::Dispatch;
use gpui_kit::component::input::{Enter, Escape, IndentInline, MoveDown, MoveUp, OutdentInline};
use std::{cell::RefCell, rc::Rc};

impl ComposerField {
    pub(super) fn composer_key(
        &mut self,
        action: &Dispatch,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(action.id.as_str(), "send_message" | "newline_in_message") {
            cx.propagate();
            return;
        }
        if self.input.read(cx).is_composing() || !self.input.read(cx).is_editable() {
            return;
        }
        if action.id == "send_message" {
            let _ = self.owner.update(cx, |owner, cx| owner.send(w, cx));
        } else {
            newline(&self.input, w, cx);
        }
    }
}

pub(crate) fn newline(input: &Entity<TextareaState>, w: &mut Window, cx: &mut App) {
    // 走用户输入路径，选区替换后同步草稿、候选和保存按钮。
    input.update(cx, |field, cx| {
        field.replace_text_in_range(None, "\n", w, cx)
    });
}

// GPUI 先派发绑定的动作，候选菜单必须先于输入组件和发送动作处理按键。
pub(crate) fn suggestion_keys<T: 'static>(
    input: Div,
    handle: fn(&mut T, &str, &mut Window, &mut Context<T>),
    cx: &Context<T>,
) -> Div {
    input
        .capture_action(cx.listener(move |s, _: &Escape, w, cx| handle(s, "escape", w, cx)))
        .capture_action(cx.listener(move |s, _: &MoveUp, w, cx| handle(s, "up", w, cx)))
        .capture_action(cx.listener(move |s, _: &MoveDown, w, cx| handle(s, "down", w, cx)))
        .capture_action(cx.listener(move |s, _: &IndentInline, w, cx| handle(s, "tab", w, cx)))
        .capture_action(
            cx.listener(move |s, _: &OutdentInline, w, cx| handle(s, "shift-tab", w, cx)),
        )
        .capture_action(cx.listener(move |s, action: &Enter, w, cx| {
            if action.shift || action.secondary {
                cx.propagate();
            } else {
                handle(s, "enter", w, cx);
            }
        }))
        .capture_action(cx.listener(move |s, action: &Dispatch, w, cx| {
            if action.id == "send_message" {
                handle(s, "enter", w, cx);
            } else {
                cx.propagate();
            }
        }))
}

// 仅接管文本框外的留白。正文的拖选、双击和附件点击由输入组件自行处理。
pub(crate) fn focus_blank(
    (field, event): (&Entity<TextareaState>, &MouseDownEvent),
    w: &mut Window,
    cx: &mut App,
) {
    if w.default_prevented() || event.click_count != 1 {
        return;
    }
    field.update(cx, |input, cx| {
        if input.is_composing() || !input.is_editable() {
            return;
        }
        let mut point = event.position;
        if let Some(rows) = input.visible_row_range() {
            if let Some(first) = input.row_bounds(rows.start) {
                point.y = point.y.max(first.top());
            }
            if let Some(last) = input.row_bounds(rows.end.saturating_sub(1)) {
                point.y = point.y.min(last.bottom() - px(1.));
            }
        }
        let (index, _) = input.index_for_mouse_position(point);
        input.focus(w, cx);
        input.set_selected_range(index..index, cx);
        w.prevent_default();
    });
}

pub(crate) fn blank_toolbar(bar: Div, field: Entity<TextareaState>) -> Div {
    let controls = Rc::new(RefCell::new(Vec::<Bounds<Pixels>>::new()));
    let regions = controls.clone();
    bar.cursor_text()
        .on_children_prepainted(move |bounds, _, _| {
            *regions.borrow_mut() = bounds;
        })
        .on_mouse_down(MouseButton::Left, move |event, w, cx| {
            if !controls
                .borrow()
                .iter()
                .any(|b| b.contains(&event.position))
            {
                focus_blank((&field, event), w, cx);
            }
        })
}
