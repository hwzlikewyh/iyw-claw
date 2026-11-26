use super::super::source::Item;
use super::*;
use crate::{
    display_preferences::{Display, ProcessMode},
    process_data::Step,
    process_fold::Fold,
    process_surface::{ProcessSurface, Stage},
};
use std::{cell::RefCell, collections::HashMap, ops::Range, time::Duration};

enum Entry {
    Text(Range<usize>),
    Image(usize),
    Process(String, Entity<ProcessSurface>),
}
struct Disclosure {
    fold: Fold,
    choice: Option<bool>,
    default_open: bool,
}
#[derive(Default)]
pub(super) struct Timeline {
    entries: Vec<Entry>,
    disclosure: Rc<RefCell<Option<Disclosure>>>,
    failed: bool,
    finished_live: Cell<Option<std::time::Instant>>,
    footer_enter: crate::message_entrance::Entrance,
    timer_armed: Cell<bool>,
}
impl Timeline {
    pub fn update(&mut self, order: Vec<Item>, steps: Vec<Step>, cx: &mut App) {
        let mut old: HashMap<_, _> = self
            .entries
            .drain(..)
            .filter_map(|part| match part {
                Entry::Process(key, entity) => Some((key, entity)),
                _ => None,
            })
            .collect();
        self.failed = steps.iter().any(|step| step.status == "failed");
        let mut steps = steps.into_iter();
        for item in order {
            let entry = match item {
                Item::Text(range) => Entry::Text(range),
                Item::Image(index) => Entry::Image(index),
                Item::Steps(range) => {
                    let run: Vec<_> = steps.by_ref().take(range.len()).collect();
                    // 分页可把首条孤立结果与上一页的调用配对，工具调用 ID 仍可用于找回展开状态。
                    let key = run
                        .iter()
                        .find(|step| step.call())
                        .unwrap_or(&run[0])
                        .key
                        .clone();
                    let view = match run.iter().find_map(|s| old.remove(&s.key)) {
                        Some(view) => {
                            view.update(cx, |s, cx| s.sync(run, Stage::Settled, cx));
                            view
                        }
                        None => cx.new(|_| ProcessSurface::new(run, Stage::Settled)),
                    };
                    Entry::Process(key, view)
                }
            };
            self.entries.push(entry);
        }
    }
    pub(super) fn stream_ended(&self) {
        self.timer_armed.set(false);
        self.footer_enter.begin();
        self.finished_live.set(Some(std::time::Instant::now()));
    }

    pub(super) fn animate_footer(&self, footer: Div, w: &mut Window, cx: &App) -> Div {
        self.footer_enter
            .render(footer, (Duration::from_millis(160), 2.), w, cx)
    }

    fn settling(&self, (reading, focus): (bool, &FocusHandle), w: &mut Window, cx: &App) -> bool {
        const SETTLE: Duration = Duration::from_millis(650);
        let Some(start) = self.finished_live.get() else {
            return false;
        };
        if reading || focus.contains_focused(w, cx) {
            return true;
        }
        let Some(delay) = SETTLE.checked_sub(start.elapsed()) else {
            self.finished_live.set(None);
            let mut state = self.disclosure.borrow_mut();
            state.get_or_insert_with(|| Disclosure {
                fold: Fold::new(true),
                choice: None,
                default_open: true,
            });
            return false;
        };
        if !self.timer_armed.replace(true) {
            w.spawn(cx, async move |cx| {
                cx.background_executor().timer(delay).await;
                let _ = cx.update(|w, _| w.refresh());
            })
            .detach();
        }
        true
    }
    fn sample(&self, w: &mut Window, cx: &App) -> bool {
        let prefs = Display::process(cx);
        let default_open = prefs.mode == ProcessMode::Full
            || !prefs.collapse_completed_turn
            || (prefs.auto_open_errors && self.failed);
        let mut state = self.disclosure.borrow_mut();
        let d = state.get_or_insert_with(|| Disclosure {
            fold: Fold::new(default_open),
            choice: None,
            default_open,
        });
        if d.default_open != default_open {
            d.default_open = default_open;
            if d.choice.is_none() && default_open != d.fold.open {
                d.fold.toggle();
            }
        }
        if d.fold.sample(cx.reduce_motion() || !w.is_visible()) {
            w.request_animation_frame();
        }
        d.fold.open || d.fold.height > 0.
    }
    fn trigger(&self, label: String, cx: &App) -> Div {
        let state = self.disclosure.clone();
        let arrow = state.borrow().as_ref().unwrap().fold.arrow(14.);
        gpui_kit::component::h_flex().child(
            crate::process_surface::fold_button("process-record", &label, cx)
                .child(label)
                .child(arrow)
                .on_click(move |_, w, _| {
                    if let Some(d) = state.borrow_mut().as_mut() {
                        d.fold.toggle();
                        d.choice = Some(d.fold.open);
                    }
                    w.refresh();
                }),
        )
    }
}
impl Turn {
    pub(super) fn assistant(
        &self,
        agent: &str,
        host: &PictureHost,
        w: &mut Window,
        cx: &mut App,
    ) -> Div {
        let c = Colors::get(cx);
        let host = PictureHost {
            gallery: self.pictures.iter().map(|(_, p)| p.clone()).collect(),
            ..host.clone()
        };
        let timeline = &self.timeline;
        let has_process = timeline
            .entries
            .iter()
            .any(|entry| matches!(entry, Entry::Process(..)));
        let focus = w
            .use_keyed_state(
                SharedString::from(format!("reading:{}", self.body_id)),
                cx,
                |_, cx| cx.focus_handle(),
            )
            .read(cx)
            .clone();
        let settling = timeline.settling((host.reading, &focus), w, cx);
        let visible = has_process && (settling || timeline.sample(w, cx));
        let label = crate::process_surface::completion_label(self.duration);
        let status = if settling {
            div()
        } else if has_process {
            timeline.trigger(label, cx)
        } else {
            div().text_xs().text_color(c.muted_fg).child(label)
        };
        let mut items = v_flex().w_full().min_w_0().child(status.mb_2());
        items = items.child(self.timeline_body((visible, settling), &host, (w, cx)));
        if self.content.is_empty() && self.pictures.is_empty() {
            items = items.child(div().text_color(c.muted_fg).child("本次对话已完成"));
        }
        v_flex()
            .track_focus(&focus)
            .w_full()
            .min_w_0()
            .gap_3()
            .child(crate::working_mark::identity(agent, cx))
            .child(items)
    }
    fn timeline_body(
        &self,
        (visible, settling): (bool, bool),
        host: &PictureHost,
        (w, cx): (&mut Window, &mut App),
    ) -> Div {
        let mut items = v_flex().w_full().min_w_0();
        for (slot, entry) in self.timeline.entries.iter().enumerate() {
            match entry {
                Entry::Text(range) => {
                    items = items.child(div().w_full().pb(px(10.)).child(self.markdown(
                        range.clone(),
                        w,
                        cx,
                    )))
                }
                Entry::Image(index) => {
                    let key = SharedString::from(format!("{}:image:{index}", self.body_id));
                    items = items.child(picture_tile(
                        key,
                        (&self.pictures[*index].1, &host, "assistant"),
                        w,
                        cx,
                    ));
                }
                Entry::Process(_, view) if settling => {
                    items = items.child(view.clone());
                }
                Entry::Process(_, view) if visible => {
                    let state = self.timeline.disclosure.borrow();
                    items = items.child(state.as_ref().unwrap().fold.content(
                        ("archived-segment", slot),
                        v_flex().w_full().child(view.clone()),
                    ));
                }
                Entry::Process(..) => {}
            }
        }
        items
    }
}
