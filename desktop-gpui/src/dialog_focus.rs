use super::*;
use gpui_kit::component::{
    input::{AnyInputState, Escape, IndentInline, OutdentInline},
    WindowExt,
};

pub(crate) fn form_navigation(form: Div) -> Div {
    form.capture_action(|_: &IndentInline, w, cx| move_field("root::Tab", w, cx))
        .capture_action(|_: &OutdentInline, w, cx| move_field("root::TabPrev", w, cx))
}

fn move_field(action: &str, w: &mut Window, cx: &mut App) {
    let Some(AnyInputState::Textarea(input)) = w.focused_input(cx) else {
        cx.propagate();
        return;
    };
    // Kit 的表单多行框默认用 Tab 缩进。转交 Root 的导航动作，沿用当前弹窗的焦点循环。
    if !input.read(cx).is_composing() {
        let focus = input.read(cx).focus_handle(cx);
        match cx.build_action(action, None) {
            Ok(navigate) => focus.dispatch_action(navigate.as_ref(), w, cx),
            Err(error) => eprintln!("弹窗焦点导航不可用 action={action} error={error}"),
        }
    }
    w.prevent_default();
    cx.stop_propagation();
}

impl NativeDialog {
    pub(super) fn is_topmost(&self, cx: &Context<Self>) -> bool {
        self.owner.upgrade().is_some_and(|owner| {
            owner
                .read(cx)
                .native_dialogs
                .last()
                .is_some_and(|view| view.entity_id() == cx.entity_id())
        })
    }
}

impl Workspace {
    pub(super) fn restore_dialog_focus(
        &self,
        dialog: &Entity<NativeDialog>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = dialog
            .read(cx)
            .restore
            .clone()
            .filter(|focus| focus.is_rendered(w));
        if let Some(parent) = self.native_dialogs.last() {
            let scope = parent.read(cx).focus.clone();
            w.focus(
                saved
                    .as_ref()
                    .filter(|focus| scope.contains(focus, w))
                    .unwrap_or(&scope),
                cx,
            );
            return;
        }
        // 跳转或异步操作已经把焦点交给了新界面时，不再覆盖它。
        if w.focused(cx)
            .is_some_and(|focus| focus.is_rendered(w) && !dialog.read(cx).focus.contains(&focus, w))
        {
            return;
        }
        if let Some(target) = saved {
            w.focus(&target, cx);
        } else if self.dialog_count == 1 {
            let draft = self.displayed_topic()
                .and_then(|id| self.bots.inputs.get(&id))
                .or_else(|| self.page_view.is_none().then_some(&self.draft));
            if let Some(input) = draft.filter(|field| field.read(cx).is_editable()) {
                let focus = input.read(cx).focus_handle(cx);
                if focus.is_rendered(w) {
                    w.focus(&focus, cx);
                }
            }
        }
    }

    // 输入组件处理 Escape 后会清空 marked range 并继续冒泡，需在捕获阶段判定。
    pub(crate) fn dialog_escape(&mut self, _: &Escape, w: &mut Window, cx: &mut Context<Self>) {
        let composing = match w.focused_input(cx) {
            Some(AnyInputState::Input(input)) => input.read(cx).is_composing(),
            Some(AnyInputState::Textarea(input)) => input.read(cx).is_composing(),
            Some(AnyInputState::Editor(input)) => input.read(cx).is_composing(),
            _ => false,
        };
        if composing {
            cx.stop_propagation();
        } else {
            cx.propagate();
        }
    }
}
