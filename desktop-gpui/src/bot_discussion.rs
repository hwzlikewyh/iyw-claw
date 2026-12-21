use super::*;
use crate::composer_dropdown::{Menu, radio};
use gpui_kit::component::popover::Popover;

const MAX_REPLIES: usize = 64;
const MIN_ROUNDS: usize = 2;
const MIN_MEMBERS: usize = 2;

pub(super) fn limit(count: usize) -> usize {
    if count < MIN_MEMBERS {
        0
    } else {
        MAX_REPLIES / count
    }
}
pub(super) fn warning(count: usize) -> &'static str {
    if count < MIN_MEMBERS {
        "请点名至少两位已启用的 Bot，或切换到全员回复。"
    } else {
        "请选择至少 2 轮，且回复总数不超过 64 条。"
    }
}
impl Group {
    pub(super) fn participants(&self, draft: &InputContent) -> Result<usize, String> {
        let ids = mentions::recipients(&send::plain(draft), &self.profiles())?;
        Ok(if ids.is_empty() && self.reply_mode == "all" {
            self.members.iter().filter(|m| m.bot.enabled).count()
        } else {
            ids.len()
        })
    }
}
impl Workspace {
    pub(super) fn round_picker(
        &self,
        (topic, count, blocked): (i32, usize, bool),
        cx: &Context<Self>,
    ) -> Div {
        let rounds = self.bots.room.rounds;
        let max = limit(count);
        let label = rounds.map_or("轮数自动".into(), |n| format!("{n} 轮"));
        let owner = cx.weak_entity();
        let trigger = Button::new("bot-rounds")
            .custom(crate::composer_dropdown::trigger_style(cx))
            .small()
            .h_7()
            .text_xs()
            .accessibility_label(format!("讨论轮数 {label}"))
            .label(label)
            .tooltip(warning(0))
            .dropdown_caret(true)
            .disabled(blocked || (rounds.is_none() && max < MIN_ROUNDS));
        let picker = Popover::new("round-options")
            .anchor(Anchor::BottomLeft)
            .appearance(false)
            .trigger(trigger)
            .content(move |_, w, cx| {
                let mut menu = Menu::default();
                menu.heading("讨论轮数", cx);
                let last = max.max(rounds.unwrap_or_default());
                for n in std::iter::once(None).chain((MIN_ROUNDS..=last).map(Some)) {
                    let owner = owner.clone();
                    let label = n.map_or("轮数自动".into(), |n| format!("{n} 轮"));
                    let row = menu.row(label.clone(), cx, move |_, cx| {
                        let _ = owner.update(cx, |s, cx| s.choose_rounds(topic, n, cx));
                    }).disabled(n.is_some_and(|n| n > max)).child(div().flex_1().child(label));
                    menu.push(radio(row, n == rounds, cx), w, cx);
                }
                menu.render(("讨论轮数", 12., 0.6), w, cx)
            });
        h_flex().gap_1p5().flex_wrap().child(picker).when_some(rounds, |row, n| {
            if n > max {
                row.child(div().text_color(crate::appearance::Colors::get(cx).danger()).child(warning(count)))
            } else {
                row.child(format!("预计 {} 条回复", n * count))
            }
        })
    }
    fn choose_rounds(&mut self, topic: i32, n: Option<usize>, cx: &mut Context<Self>) {
        if self.displayed_topic() == Some(topic) && !self.bots.room.running() {
            self.bots.room.rounds = n;
            self.bots.error = None;
            cx.notify();
        }
    }
}
