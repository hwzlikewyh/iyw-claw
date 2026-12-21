use super::super::source::Item;
use super::*;
use crate::{
    display_preferences::{Display, ProcessMode},
    process_data::Step,
    process_fold::Fold,
    process_surface::ArchivedProcess,
};
use std::{cell::RefCell, collections::HashMap, ops::Range, time::Duration};

enum Entry {
    Text(Range<usize>),
    Image(usize),
    Process(String, ArchivedProcess),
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
    pub fn update(&mut self, order: Vec<Item>, steps: Vec<Step>) {
        let mut old: HashMap<_, _> = self.entries.drain(..).filter_map(|part| match part {
            Entry::Process(key, run) => Some((key, run)),
            _ => None,
        }).collect();
        self.failed = steps.iter().any(|step| step.status == "failed");
        for item in order {
            let entry = match item {
                Item::Text(range) => Entry::Text(range),
                Item::Image(index) => Entry::Image(index),
                Item::Steps(range) => {
                    let run = &steps[range.clone()];
                    let key = run.iter().find(|step| step.call()).unwrap_or(&run[0]).key.clone();
                    // 向前翻页后首条孤立结果可能与前一页中的调用合并。
                    let previous = run.iter().find_map(|s| old.remove(&s.key));
                    Entry::Process(key, ArchivedProcess::new(range, previous))
                }
            };
            self.entries.push(entry);
        }
    }

    fn has_process(&self) -> bool {
        self.entries.iter().any(|entry| matches!(entry, Entry::Process(..)))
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
    fn sample(&self, settling: bool, w: &mut Window, cx: &App) -> bool {
        let prefs = Display::process(cx);
        let default_open = settling || prefs.mode == ProcessMode::Full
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
        let open = state.borrow().as_ref().unwrap().fold.open;
        gpui_kit::component::h_flex().child(
            crate::process_surface::fold_button("process-record", &label, cx)
                .aria_expanded(open)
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
    pub(in crate::transcript) fn disclosure_choice(&self) -> Option<bool> {
        self.timeline.disclosure.borrow().as_ref().and_then(|d| d.choice)
    }

    pub(in crate::transcript) fn restore_disclosure(&self, open: bool) {
        *self.timeline.disclosure.borrow_mut() = Some(Disclosure {
            fold: Fold::new(open),
            choice: Some(open),
            default_open: open,
        });
    }

    fn process_steps(&self, cache: &mut Option<Vec<Step>>, range: Range<usize>) -> Vec<Step> {
        let all = cache.get_or_insert_with(|| Projection::group(&self.records).steps);
        all[range].to_vec()
    }

    pub(crate) fn channel_message(&self, host: &PictureHost, w: &mut Window, cx: &mut App) -> Div {
        let c = Colors::get(cx);
        let time = self.records.first().and_then(|r| {
            crate::relative_time::local_date_text(&r.timestamp, "%Y-%m-%d %H:%M")
        });
        let role = match self.role() { "user" => "用户", "system" => "系统", _ => "助手" };
        let mut row = v_flex().w_full().min_w_0().gap_2().px_4().py_3()
            .border_b_1().border_color(c.border)
            .when(self.role() == "user", |v| v.bg(c.muted.opacity(0.3)))
            .child(gpui_kit::component::h_flex().flex_wrap().gap_2().text_xs()
                .line_height(rems(1.)).text_color(c.muted_fg)
                .child(div().font_weight(FontWeight::MEDIUM).text_color(c.foreground).child(role))
                .children(time))
            .child(self.body(host, w, cx));
        if !self.resources.is_empty() {
            row = row.child(crate::history_references::resources::view(&self.resources, w, cx));
        }
        if !self.timeline.has_process() { return row; }
        let state = self.system_open.clone();
        let open = state.get();
        let button = crate::process_surface::fold_button("channel-message-process", "处理过程", cx)
            .aria_expanded(open)
            .child(Icon::new(if open { IconName::ChevronDown } else { IconName::ChevronRight }).size_3())
            .child("处理过程")
            .on_click(move |_, w, _| { state.set(!state.get()); w.refresh(); });
        row.child(button).when(open, |v| {
            let mut cache = None;
            let process = self.timeline.entries.iter().filter_map(|entry| {
                let Entry::Process(_, run) = entry else { return None };
                Some(run.mount(|r| self.process_steps(&mut cache, r), w, cx))
            });
            v.child(v_flex().mt_2().children(process))
        })
    }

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
        let has_process = timeline.has_process();
        let focus = w
            .use_keyed_state(
                SharedString::from(format!("reading:{}", self.body_id)),
                cx,
                |_, cx| cx.focus_handle(),
            )
            .read(cx)
            .clone();
        let settling = timeline.settling((host.reading, &focus), w, cx);
        let visible = has_process && timeline.sample(settling, w, cx);
        let label = self.outcome.label(self.duration);
        let status = if has_process {
            timeline.trigger(label, cx)
        } else {
            div().text_xs().text_color(c.muted_fg).child(label)
        };
        let mut items = v_flex().w_full().min_w_0().child(status.mb_2());
        items = items.child(self.timeline_body(visible, &host, (w, cx)))
            .children(self.registration.artwork.buttons(&host.workspace, cx));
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
        visible: bool,
        host: &PictureHost,
        (w, cx): (&mut Window, &mut App),
    ) -> Div {
        let mut items = v_flex().w_full().min_w_0();
        let mut cache = None;
        for (slot, entry) in self.timeline.entries.iter().enumerate() {
            match entry {
                Entry::Text(range) => {
                    items = items.child(div().w_full().pb(px(10.)).child(self.markdown(
                        range.clone(),
                        &host,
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
                Entry::Process(_, run) if visible => {
                    let view = run.mount(|r| self.process_steps(&mut cache, r), w, cx);
                    let state = self.timeline.disclosure.borrow();
                    items = items.child(state.as_ref().unwrap().fold.content(
                        ("archived-segment", slot),
                        v_flex().w_full().child(view),
                    ));
                }
                Entry::Process(..) => {}
            }
        }
        items
    }
}
