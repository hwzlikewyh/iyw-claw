use crate::relative_time::MessageTime;
use serde_json::Value;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Outcome {
    Completed,
    Interrupted,
    Stopped,
    #[default]
    Ended,
    Unconfirmed,
}

impl Outcome {
    pub fn from_reason(reason: &str) -> Self {
        match reason {
            "end_turn" => Self::Completed,
            "cancelled" => Self::Stopped,
            "" => Self::Ended,
            _ => Self::Interrupted,
        }
    }

    pub fn presentation(self, has_result: bool) -> Self {
        match self {
            Self::Stopped | Self::Interrupted => self,
            _ if !has_result => Self::Unconfirmed,
            _ => self,
        }
    }

    pub fn label(self, duration: Option<u64>) -> String {
        let label = match self {
            Self::Completed => "已完成",
            Self::Interrupted => "回复中断",
            Self::Stopped => "已停止",
            Self::Ended => "回复已结束",
            Self::Unconfirmed => "未返回结果",
        };
        crate::process_surface::completion_label(duration).replacen("已完成", label, 1)
    }

    pub fn notice(self) -> Option<&'static str> {
        match self {
            Self::Interrupted => Some("回复中断，可能是网络或模型波动。"),
            Self::Stopped => Some("本轮回复已停止。"),
            Self::Unconfirmed => Some("本轮未返回结果。"),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Completion {
    pub id: String,
    pub started: i64,
    pub ended: i64,
    pub outcome: Outcome,
    pub first_response_ms: Option<i64>,
}

impl Completion {
    pub fn from_event(event: &Value, snapshot: &Value) -> Option<Self> {
        let outcome = match event["type"].as_str()? {
            "turn_complete" => Outcome::from_reason(event["stop_reason"].as_str()?),
            _ => return None,
        };
        let started = millis(&event["activity"]["started_at"])?;
        let ended = millis(&event["activity"]["sampled_at"])?;
        if ended < started {
            return None;
        }
        Some(Self {
            id: snapshot["live_message"]["id"]
                .as_str()
                .filter(|_| millis(&snapshot["activity"]["started_at"]) == Some(started))
                .unwrap_or("")
                .into(),
            started,
            ended,
            outcome,
            first_response_ms:None,
        })
    }

    pub fn contains(&self, time: i64) -> bool {
        (self.started..=self.ended).contains(&time)
    }
}

pub(crate) fn millis(value: &Value) -> Option<i64> {
    MessageTime::parse(value.as_str()?, false).map(|time| time.millis)
}

pub(crate) fn notice(
    outcome: Outcome,
    target: Option<(gpui_kit::WeakEntity<crate::workspace::Workspace>, u64, bool)>,
    cx: &gpui_kit::App,
) -> gpui_kit::Div {
    use gpui_kit::{base::Button, *};
    let Some(label) = outcome.notice() else {
        return div();
    };
    let body = div()
        .text_sm()
        .text_color(crate::appearance::Colors::get(cx).muted_fg);
    let Some((owner, epoch, busy)) = target else {
        return body.child(label);
    };
    body.child(
        Button::new("continue-interrupted-turn")
            .accessibility_label("继续当前任务")
            .min_h(rems(2.25))
            .disabled(busy)
            .child(format!("{label} 点击继续"))
            .on_click(move |_, w, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if s.epoch == epoch && !s.cards.waiting() {
                        s.submit_prompt(
                            crate::composer_content::PromptDraft::plain("继续完成当前任务。"),
                            w,
                            cx,
                        );
                    }
                });
            }),
    )
}

pub(crate) fn unfinished_badge(id: i32, color: gpui_kit::Hsla)->impl gpui_kit::IntoElement {
    use gpui_kit::{component::{Icon,tooltip::Tooltip},*};
    let hint=crate::native_language::label("Folder",&["sidebar","statusCancelledBadge"])
        .unwrap_or("本轮未完成");
    div().id(("turn-unfinished",id as usize)).aria_label(hint)
        .tooltip(move |w,cx|Tooltip::new(hint).build(w,cx))
        .child(Icon::from(gpui_kit::assets::IconName::CircleX).size(px(14.)).text_color(color))
}
