use crate::{appearance::Colors, dialog_controls::text, workspace::Workspace};
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex},
    prelude::FluentBuilder,
    *,
};
#[path = "chat_failure_state.rs"]
mod state;
#[path="failure_balance.rs"] mod balance;

#[derive(Default)]
pub(crate) struct ChatFailure {
    title: String,
    pub(crate) disconnected: bool,
    pub(crate) needs_diagnosis: bool,
    pub(crate) refresh_balance: bool,
    pub(crate) retry: crate::request_retry::Retry,
    pub(crate) diagnostics: crate::request_diagnostics::Diagnostics,
    detail: String,
    expanded: bool,
    dismissed: bool,
    retry_allowed: bool,
    pub last_prompt: Option<crate::composer_content::PromptDraft>,
    message_id: String,
    accepted: Option<(String, Option<i64>)>,
    history_start: Option<i64>,
    history_id: Option<String>,
    last_snapshot: String,
    pub(crate) terminal_received: bool,
}
impl Workspace {
    pub(crate) fn show_send_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.composer_activity.update(cx,|s,cx|s.reset(cx));
        self.status.clear();
        self.history.clear_pending();
        self.snapshot_after = None;
        self.failure.show(&error);
        self.refresh_failure_balance(cx);
        if self.failure.needs_diagnosis {
            self.diagnose_request(false, cx);
        }
    }
    pub(crate) fn chat_status_view(&self, cx: &Context<Self>) -> Div {
        v_flex()
            .w_full()
            .min_w_0()
            .children(self.queue_view(cx))
            .children(self.followup_status(cx))
            .child(self.failure_banner(cx))
            .child(self.retry_status_view(cx))
    }
    fn followup_status(&self, cx: &Context<Self>) -> Option<Div> {
        use gpui_kit::{assets::IconName, component::{Icon,button::ButtonVariants,Disableable}};
        let chat = self.tab_id();
        let c = Colors::get(cx);
        let row = h_flex().mx_4().my_1().gap_1().min_w_0().px_1p5().py_1()
            .rounded(px(6.)).border_1().border_color(c.border.opacity(0.7)).bg(c.muted.opacity(0.4)).text_xs();
        if self.delivery.submitting(chat) && !self.delivery.dispatching(chat) {
            return Some(row.text_color(c.muted_fg)
                .child(Icon::from(IconName::LoaderCircle).size_3())
                .child("正在提交追加消息…"));
        }
        let (id, message) = self.delivery.failure(chat)?;
        let id = id.to_owned();
        let hint = message.to_owned();
        Some(row.text_color(c.danger())
            .child(div().id("followup-detail").flex_1().min_w_0().truncate()
                .child(text(message.to_owned()))
                .tooltip(move |w,cx|gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w,cx)))
            .child(gpui_kit::component::button::Button::new("retry-followup")
                .ghost().h_6().px_1().rounded(px(4.)).text_xs().text_color(c.primary)
                .icon(Icon::from(IconName::RotateCcw).size_3())
                .accessibility_label("重试追加消息").tooltip("重试追加消息").label("重试")
                .disabled(self.followup_blocked())
                .on_click(cx.listener(move |s,_,w,cx|s.retry_followup(&id,w,cx)))))
    }
    fn failure_banner(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let f = &self.failure;
        if f.title.is_empty() || f.dismissed {
            return if self.status.is_empty() || self.pending || self.busy {
                div()
            } else {
                div()
                    .px_4()
                    .py_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(div().truncate().child(text(self.status.clone())))
            };
        }
        let retryable = f.retry_allowed
            && (f.last_prompt.is_some()
                || self
                    .history
                    .last_prompt(f.history_id.as_deref(), f.history_start)
                    .is_some());
        let title = div()
            .min_w_0()
            .flex_1()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .child(text(f.title.clone()));
        let mut row = h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .flex_wrap()
            .child(crate::sidebar_controls::icon(
                include_bytes!("../assets/account/AlertCircle.svg"),
                14.,
            ))
            .child(title);
        if retryable {
            let epoch = self.epoch;
            row = row.child(
                failure_button("retry-failed-turn", "重试", c)
                    .disabled(
                        self.busy
                            || self.pending
                            || self.streaming
                            || self.uploading
                            || self.cards.waiting()
                            || self.delivery.submitting(self.tab_id())
                            || self.controls.saving.is_some(),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.epoch != epoch || !s.failure.retry_allowed {
                            return;
                        }
                        let last = s.failure.last_prompt.clone().or_else(|| {
                            s.history
                                .last_prompt(
                                    s.failure.history_id.as_deref(),
                                    s.failure.history_start,
                                )
                                .map(crate::composer_content::PromptDraft::plain)
                        });
                        if let Some(last) = last {
                            s.submit_prompt(last, w, cx);
                        }
                    })),
            );
        }
        row = row.child(
            failure_button("failure-details", "展开/收起详情", c)
                .child(crate::sidebar_controls::icon(
                    if f.expanded {
                        include_bytes!("../assets/settings/ChevronDown.svg").as_slice()
                    } else {
                        include_bytes!("../assets/dialog/ChevronRight.svg").as_slice()
                    },
                    14.,
                ))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.failure.expanded = !s.failure.expanded;
                    cx.notify();
                })),
        );
        row = row.child(
            failure_button("failure-dismiss", "忽略", c)
                .child(crate::sidebar_controls::icon(
                    include_bytes!("../assets/dialog/X.svg"),
                    14.,
                ))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.failure.dismissed = true;
                    cx.notify();
                })),
        );
        v_flex()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .px_4()
            .py_2()
            .text_xs()
            .text_color(c.danger())
            .rounded(rems(0.5))
            .mb_2()
            .border_1()
            .border_color(c.danger().opacity(0.2))
            .bg(c.background.blend(c.danger().opacity(0.05)))
            .child(row)
            .when(f.expanded && f.needs_diagnosis, |p| {
                p.child(self.diagnostics_view("failure-diagnosis", cx))
            })
            .when(f.expanded, |p| {
                p.child(
                    div()
                        .id("failure-detail-text")
                        .role(Role::Status)
                        .aria_label(f.detail.clone())
                        .min_w_0()
                        .max_h(px(96.))
                        .overflow_y_scroll()
                        .mt(px(6.))
                        .pl(px(22.))
                        .text_size(px(11.))
                        .child(text(f.detail.clone())),
                )
            })
    }
}
fn failure_button(id: &'static str, name: &'static str, c: Colors) -> Button {
    Button::new(id)
        .accessibility_label(name)
        .flex()
        .h(px(24.))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .when(id == "retry-failed-turn", |b| {
            b.px_2()
                .border_1()
                .border_color(c.border)
                .bg(c.background)
                .child(text(name))
        })
}

impl Workspace {
    fn retry_status_view(&self, cx: &Context<Self>) -> Div {
        let retry = &self.failure.retry;
        if !retry.active {
            return div();
        }
        let c = Colors::get(cx);
        let amber = Hsla::from(rgb(if c.dark { 0xfcd34d } else { 0xb45309 }));
        v_flex()
            .w_full()
            .min_w_0()
            .mb_2()
            .rounded(px(8.))
            .border_1()
            .border_color(Hsla::from(rgb(0xf59e0b)).opacity(0.30))
            .bg(c.background.blend(Hsla::from(rgb(0xf59e0b)).opacity(0.10)))
            .px_3()
            .py_2()
            .gap_1()
            .text_xs()
            .text_color(amber)
            .child(
                h_flex().gap_2()
                    .id("retry-countdown")
                    .role(Role::Status)
                    .child(crate::sidebar_controls::icon(include_bytes!("../assets/account/AlertCircle.svg"),16.))
                    .child(retry.label()),
            )
            .when(!retry.reason.is_empty(), |v| {
                v.child(text(retry.reason.clone()))
            })
            .when(retry.diagnose, |v| {
                v.child(Button::new("toggle-retry-diagnosis")
                    .accessibility_label("诊断详情")
                    .flex().items_center().justify_start().gap_1().mt_2().pt_2().border_t_1()
                    .border_color(amber.opacity(0.15)).cursor_pointer()
                    .child(if retry.expanded { "▾ 诊断详情" } else { "▸ 诊断详情" })
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.failure.retry.expanded = !s.failure.retry.expanded;
                        cx.notify();
                    })))
                    .when(retry.expanded, |v| v.child(self.diagnostics_view("retry-diagnosis", cx)))
            })
    }
    fn diagnostics_view(&self, id: &'static str, cx: &Context<Self>) -> Div {
        let diagnostics = &self.failure.diagnostics;
        let mut body = v_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .mt_2()
            .text_color(Colors::get(cx).muted_fg);
        if diagnostics.loading {
            body = body.child("正在检查主机和网络…");
        }
        for line in &diagnostics.lines {
            body = body.child(text(line.clone()));
        }
        body.child(
            Button::new(id)
                .accessibility_label("重新诊断")
                .disabled(diagnostics.loading)
                .child("重新诊断")
                .on_click(cx.listener(|s, _, _, cx| s.diagnose_request(true, cx))),
        )
    }
}
