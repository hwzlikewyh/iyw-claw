use super::*;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    Disableable,
};
use gpui_kit::{base::Button as Row, component::popover::Popover};

const SEND_PAGE: &str = "把这个页面发给对话";

impl Browser {
    pub(in crate::browser_panel) fn page_menu(&self, cx: &Context<Self>) -> AnyElement {
        if self.tools.picker.is_some() {
            return Button::new("cancel-browser-selection")
                .ghost()
                .small()
                .icon(IconName::Close)
                .label("选择中…")
                .text_color(rgb(0x7c3aed))
                .bg(rgba(0x8b5cf61a))
                .tooltip("取消选择元素")
                .accessibility_label("取消选择元素")
                .on_click(cx.listener(|s, _, w, cx| s.cancel_pick(w, cx)))
                .into_any_element();
        }
        let owner = cx.weak_entity();
        let content = owner.clone();
        let busy = self.tools.pending.is_some();
        Popover::new("browser-tools-menu")
            .anchor(Anchor::TopRight)
            .appearance(false)
            .open(self.tools.menu)
            .trigger(
                Button::new("browser-send-page")
                    .ghost()
                    .small()
                    .size_7()
                    .icon(Icon::from(IconName::MousePointer2).size(px(14.)))
                    .tooltip(SEND_PAGE)
                    .accessibility_label(SEND_PAGE)
                    .disabled(busy || self.current().is_none())
                    .loading(busy),
            )
            .on_open_change(move |open, _, cx| {
                let _ = owner.update(cx, |s, cx| {
                    s.tools.menu = *open;
                    s.restore_page(cx);
                });
            })
            .content(move |_, _, cx| {
                content
                    .update(cx, |s, cx| s.menu_rows(cx))
                    .unwrap_or_else(|_| div())
            })
            .into_any_element()
    }

    fn menu_rows(&self, cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        let (text, control, account) = self.menu_labels();
        let note = |text: &'static str| {
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        v_flex()
            .w(rems(15.))
            .p_1()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .shadow_lg()
            .child(note(SEND_PAGE))
            .child(self.menu_row(
                ("选择一个元素", IconName::MousePointer2, Action::Select),
                cx,
            ))
            .child(self.menu_row(("发送一张截图", IconName::Camera, Action::Send), cx))
            .child(self.menu_row(("标注一张截图…", IconName::PencilLine, Action::Edit), cx))
            .child(self.menu_row((SEND_PAGE, IconName::Share2, Action::Share), cx))
            .child(div().my_1().h(px(1.)).bg(theme.border))
            .child(
                h_flex()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(Icon::from(IconName::Bug).size_4())
                    .child(text),
            )
            .child(self.menu_row((control, IconName::Hand, Action::Hold), cx))
            .child(note(account))
    }

    fn menu_labels(&self) -> (String, &'static str, &'static str) {
        let errors = self.current().map(|t| t.page_errors).unwrap_or(0);
        let text = if errors == 0 {
            "这个页面没有错误".to_owned()
        } else {
            format!("这个页面有 {errors} 个错误")
        };
        let control = if self.state.held {
            "恢复 Agent 控制"
        } else {
            "暂停 Agent 控制"
        };
        let account = if self.state.login.as_deref() == Some("authenticated") {
            "已登录 IYW"
        } else {
            "未登录 IYW"
        };
        (text, control, account)
    }
    fn menu_row(
        &self,
        (text, icon, action): (&'static str, IconName, Action),
        cx: &Context<Self>,
    ) -> Row {
        let hover = cx.theme().muted;
        let disabled =
            action != Action::Hold && self.current().is_none_or(|tab| tab.url == "about:blank");
        Row::new(("browser-page-action", action as usize))
            .accessibility_label(text)
            .bg(transparent_black())
            .justify_start()
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded_md()
            .text_sm()
            .disabled(disabled)
            .when(disabled, |v| v.opacity(0.5))
            .when(!disabled, |v| {
                v.hover(move |v| v.bg(hover))
                    .focus_visible(move |v| v.bg(hover))
            })
            .child(Icon::from(icon).size_4())
            .child(text)
            .on_click(cx.listener(move |s, _, w, cx| {
                if !disabled {
                    s.perform(action, w, cx)
                }
            }))
    }
}
