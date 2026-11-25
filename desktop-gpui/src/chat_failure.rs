use crate::{appearance::Colors, dialog_controls::text, workspace::Workspace};
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex},
    prelude::FluentBuilder,
    *,
};
use serde_json::Value;

#[derive(Default)]
pub(crate) struct ChatFailure {
    title: String,
    detail: String,
    expanded: bool,
    dismissed: bool,
    pub last_prompt: Option<crate::composer_content::PromptDraft>,
    last_snapshot: String,
}
impl ChatFailure {
    pub fn begin(&mut self, value: &crate::composer_content::PromptDraft) {
        self.last_prompt = Some(value.clone());
        self.title.clear();
        self.detail.clear();
        self.dismissed = false;
        self.expanded = false;
    }
    pub fn show(&mut self, raw: &str) {
        let lower = raw.to_lowercase();
        let (title, detail) = if lower.contains("cloud model gateway connection failed")
            || lower.contains("cloud_gateway_connect")
        {
            (
                "服务暂时不可用，请稍后重试。",
                "HTTP 502 · 云模型网关连接失败。",
            )
        } else if lower.contains("502") || lower.contains("bad gateway") {
            (
                "服务暂时不可用，请稍后重试。",
                "HTTP 502 · 上游服务返回网关错误。",
            )
        } else if lower.contains("timeout") || lower.contains("timed out") || lower.contains("504")
        {
            ("请求超时，请稍后重试。", "等待服务响应超时。")
        } else if lower.contains("401") || lower.contains("unauthorized") {
            ("登录状态已失效，请重新登录。", "服务拒绝了当前身份凭据。")
        } else if lower.contains("429") || lower.contains("rate limit") {
            ("请求过于频繁，请稍后重试。", "服务暂时限制了请求频率。")
        } else if lower.contains("dns") || lower.contains("connection refused") {
            ("网络连接失败，请检查网络后重试。", "未能连接到服务。")
        } else if raw.is_ascii() {
            ("请求失败，请稍后重试。", "服务未能完成本轮请求。")
        } else {
            ("请求失败，请稍后重试。", raw)
        };
        let detail = detail
            .split_whitespace()
            .map(|s| {
                if s.contains("://") || s.contains("Bearer") {
                    "[已隐藏]"
                } else {
                    s
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        if title != self.title || detail != self.detail {
            self.expanded = false;
        }
        self.title = title.into();
        self.detail = detail;
        self.dismissed = false;
    }
    pub fn snapshot(&mut self, data: &Value) {
        let active = data["session_failures"].as_array().and_then(|v| {
            v.iter()
                .rev()
                .find(|r| r["resolved"] != true && r["severity"] != "warning")
        });
        let message = active
            .and_then(|r| {
                r["details"]
                    .as_str()
                    .filter(|d| !d.is_empty())
                    .or_else(|| r["title"].as_str())
            })
            .or_else(|| data["last_error"]["message"].as_str())
            .unwrap_or("")
            .trim();
        let identity = if let Some(record) = active {
            format!("{}:{}:{message}", record["id"], record["revision"])
        } else if message.is_empty() {
            String::new()
        } else {
            format!("{}:{message}", data["turn_generation"])
        };
        if identity == self.last_snapshot {
            return;
        }
        self.last_snapshot = identity;
        if message.is_empty() {
            self.title.clear();
            self.detail.clear();
        } else {
            self.show(message);
        }
    }
}
impl Workspace {
    pub(crate) fn show_send_error(&mut self, error: String) {
        self.status.clear();
        self.history.clear_pending();
        self.snapshot_after = None;
        self.failure.show(&error);
    }
    pub(crate) fn chat_status_view(&self, cx: &Context<Self>) -> Div {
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
        let retryable = f.last_prompt.is_some() || self.history.last_prompt().is_some();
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
            row = row.child(
                failure_button("retry-failed-turn", "重试", c)
                    .disabled(self.busy || self.pending || self.streaming)
                    .on_click(cx.listener(|s, _, w, cx| {
                        let last = s.failure.last_prompt.clone().or_else(|| {
                            s.history
                                .last_prompt()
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
