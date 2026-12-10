use super::{Projection, Record};
use crate::appearance::Colors;
use crate::message_image::{picture_tile, Picture, PictureHost};
use gpui_kit::base::Button;
use gpui_kit::component::{
    text::{TextView, TextViewState},
    v_flex, ActiveTheme, Icon, IconName,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::sync::Arc;
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
pub(crate) struct Turn {
    records: Vec<Rc<Record>>,
    pub(super) content: String,
    body_id: SharedString,
    enter: crate::message_entrance::Entrance,
    pictures: Vec<(usize, Arc<Picture>)>,
    resources: Vec<crate::history_references::resources::Resource>,
    duration: Option<u64>,
    timeline: timeline::Timeline,
    system_open: Rc<Cell<bool>>,
    clock: String,
    stats: footer::Stats,
    outcome: crate::turn_completion::Outcome,
    has_result: bool,
    registration: crate::reply_artifacts::Registration,
    pub(super) first_response_ms: Option<i64>,
}

impl Turn {
    pub(crate) fn share_ids(&self) -> Vec<String> {
        self.records
            .iter()
            .map(|record| record.key.clone())
            .collect()
    }
    pub(crate) fn artifact_references(&self) -> &crate::reply_artifacts::Registration {
        &self.registration
    }
    pub(super) fn set_outcome(&mut self, outcome: crate::turn_completion::Outcome) -> bool {
        let next = outcome.presentation(self.has_result);
        let changed = self.outcome != next;
        self.outcome = next;
        changed
    }
    pub(super) fn stream_ended(&self) {
        self.timeline.stream_ended();
    }
    pub(super) fn contains(&self, id: &str) -> bool {
        self.records.iter().any(|r| r.key == id)
    }
    pub(super) fn same_records(&self, records: &[Rc<Record>]) -> bool {
        self.records.len() == records.len()
            && self
                .records
                .iter()
                .zip(records)
                .all(|(a, b)| Rc::ptr_eq(a, b))
    }
    pub(crate) fn role(&self) -> &'static str {
        self.records[0].role
    }

    pub(super) fn update(&mut self, records: &[Rc<Record>], cx: &mut App) {
        let group = Projection::group(records);
        let last = records.iter().flat_map(|r| &r.blocks).last();
        self.registration = crate::reply_artifacts::Registration::from_records(
            records
                .iter()
                .map(|r| (r.key.as_str(), r.artifacts.as_slice())),
        );
        self.has_result = self.registration.has_references()
            || group
                .pictures
                .iter()
                .any(|(_, picture)| picture.has_content())
            || matches!(last, Some(super::source::Block::Text(_)));
        if self.body_id.is_empty()
            || self.content != group.content
            || self.pictures != group.pictures
            || self.resources != group.resources
        {
            self.resources = group.resources;
            self.pictures = group.pictures;
            self.content = group.content;
            // GPUI 的虚拟列表在分配行元素 ID 前测量正文。跨会话的相同消息 ID 也须隔离。
            self.body_id = uuid::Uuid::new_v4().to_string().into();
        }
        self.clock = records
            .iter()
            .rev()
            .find(|r| r.role == records[0].role)
            .and_then(|r| crate::relative_time::MessageTime::parse(&r.timestamp, true))
            .map(|time| time.local_clock)
            .unwrap_or_default();
        self.duration = group.duration;
        self.stats = footer::Stats::read(records, group.duration);
        self.timeline.update(group.order, group.steps, cx);
        self.records.clear();
        self.records.extend_from_slice(records);
    }

    pub(super) fn pending(raw: &serde_json::Value, cx: &mut App) -> Self {
        Self::pending_record(Record::read(raw, 0, &serde_json::Value::Null), cx)
    }

    pub(super) fn pending_record(record: Record, cx: &mut App) -> Self {
        let mut turn = Self::default();
        turn.enter.begin();
        turn.update(&[Rc::new(record)], cx);
        turn
    }

    fn body(&self, host: &PictureHost, window: &mut Window, cx: &mut App) -> Div {
        let host = PictureHost {
            gallery: self.pictures.iter().map(|(_, p)| p.clone()).collect(),
            ..host.clone()
        };
        let mut body = v_flex().min_w_0().gap_2();
        let mut start = 0;
        for (index, (end, picture)) in self.pictures.iter().enumerate() {
            if *end > start {
                body = body.child(self.markdown(start..*end, &host, window, cx));
            }
            let key = SharedString::from(format!("{}:image:{index}", self.body_id));
            body = body.child(picture_tile(key, (picture, &host, self.role()), window, cx));
            start = *end;
        }
        if start < self.content.len() {
            body = body.child(self.markdown(start..self.content.len(), &host, window, cx));
        }
        body
    }

    fn markdown(
        &self,
        range: std::ops::Range<usize>,
        host: &PictureHost,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let key = SharedString::from(format!("{}:text:{}", self.body_id, range.start));
        let source = &self.content[range];
        if self.role() == "user" {
            if let Some(view) = crate::history_references::view(
                source,
                (key.clone(), host.workspace.clone()),
                window,
                cx,
            ) {
                return view;
            }
        }
        let body = window.use_keyed_state(key, cx, |_, cx| {
            TextViewState::markdown(source.trim_start_matches('\n'), cx)
        });
        let text = crate::message_links::attach(
            TextView::new(&body).selectable(true),
            host.workspace.clone(),
        );
        if self.role() == "assistant" {
            text.style(crate::live_markdown::response_style())
                .into_any_element()
        } else {
            text.into_any_element()
        }
    }

    pub(crate) fn render(
        &self,
        thread: (&str, &PictureHost),
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let colors = Colors::get(cx);
        let (agent, host) = thread;
        let body = match self.role() {
            "system" => return self.system(host, window, cx),
            "user" => self.user((agent, host), window, cx),
            _ => self.assistant(agent, host, window, cx),
        };
        let body = if self.clock.is_empty() {
            body
        } else {
            let mut timed = v_flex().w_full().gap_2().min_w_0();
            if self.role() == "user" {
                timed = timed.items_end();
            }
            timed.child(body).child(self.timestamp(colors))
        };
        let body = body
            .min_w_0()
            .text_size(rems(0.875))
            .line_height(relative(1.55));
        self.enter.row(body, window, cx)
    }

    fn timestamp(&self, colors: Colors) -> Div {
        div()
            .text_size(px(11.))
            .line_height(relative(1.))
            .text_color(colors.muted_fg.opacity(0.7))
            .child(self.clock.clone())
    }

    fn user(&self, (agent, host): (&str, &PictureHost), w: &mut Window, cx: &mut App) -> Div {
        let actions = w.use_keyed_state(
            SharedString::from(format!("user-actions:{}", self.body_id)),
            cx,
            |_, _| {
                crate::user_message_actions::Actions::new(
                    (
                        self.copied_text(),
                        self.pictures.iter().map(|(_, p)| p.name.clone()).collect(),
                    ),
                    (agent.to_owned(), host.clone()),
                )
            },
        );
        v_flex()
            .w_full()
            .items_end()
            .gap(px(6.))
            .child(
                gpui_kit::component::h_flex()
                    .group("user-message")
                    .max_w(relative(0.88))
                    .min_w_0()
                    .items_end()
                    .gap_1()
                    .child(actions)
                    .when(
                        !self.content.is_empty() || !self.pictures.is_empty(),
                        |row| {
                            row.child(
                                v_flex()
                                    .min_w_0()
                                    .px_4()
                                    .py_3()
                                    .rounded(px(10.))
                                    .bg(cx.theme().secondary)
                                    .child(self.body(host, w, cx)),
                            )
                        },
                    ),
            )
            .when(!self.resources.is_empty(), |body| {
                body.child(crate::history_references::resources::view(
                    &self.resources,
                    w,
                    cx,
                ))
            })
    }

    fn system(&self, host: &PictureHost, window: &mut Window, cx: &mut App) -> Div {
        let colors = Colors::get(cx);
        let yellow = Hsla::from(rgb(0xeab308));
        let state = self.system_open.clone();
        let open = state.get();
        let header = Button::new("system-message")
            .accessibility_label("系统消息")
            .flex()
            .justify_start()
            .items_center()
            .gap_2()
            .px_3()
            .py(px(10.))
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(if colors.dark { 0xfacc15 } else { 0xa16207 }))
            .hover(move |s| s.bg(yellow.opacity(0.1)))
            .child(
                Icon::new(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size(px(14.)),
            )
            .child(Icon::new(IconName::Info).size(px(14.)))
            .child("系统消息")
            .when(!self.clock.is_empty(), |b| {
                b.child(self.timestamp(colors).ml_auto())
            })
            .on_click(move |_, w, _| {
                state.set(!state.get());
                w.refresh();
            });
        v_flex()
            .min_w_0()
            .border_1()
            .rounded(px(8.))
            .border_color(yellow.opacity(0.3))
            .bg(yellow.opacity(0.05))
            .child(header)
            .when(open, |s| {
                s.child(
                    div()
                        .px_3()
                        .pb_3()
                        .pt(px(10.))
                        .border_t_1()
                        .border_color(yellow.opacity(0.2))
                        .text_sm()
                        .text_color(colors.muted_fg)
                        .child(self.body(host, window, cx)),
                )
            })
    }
}
#[path = "transcript_completion.rs"]
mod completion;
#[path = "turn_footer.rs"]
mod footer;
#[path = "transcript_timeline.rs"]
mod timeline;
