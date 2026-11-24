use super::{sync_process, Projection, Record};
use crate::message_image::{picture_tile, Picture, PictureHost};
use crate::{appearance::Colors, process_surface::ProcessSurface};
use gpui_kit::base::Button;
use gpui_kit::component::{
    text::{TextView, TextViewState},
    v_flex, Icon, IconName,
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
    pictures: Vec<(usize, Arc<Picture>)>,
    duration: Option<u64>,
    process: Option<Entity<ProcessSurface>>,
    system_open: Rc<Cell<bool>>,
    clock: String,
}

impl Turn {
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
        if self.body_id.is_empty()
            || self.content != group.content
            || self.pictures != group.pictures
        {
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
        sync_process(&mut self.process, group.steps, false, group.duration, cx);
        self.records.clear();
        self.records.extend_from_slice(records);
    }

    pub(super) fn pending(raw: &serde_json::Value, cx: &mut App) -> Self {
        let mut turn = Self::default();
        turn.update(&[Rc::new(Record::read(raw, 0))], cx);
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
                body = body.child(self.markdown(start..*end, window, cx));
            }
            let key = SharedString::from(format!("{}:image:{index}", self.body_id));
            body = body.child(picture_tile(key, (picture, &host, self.role()), window, cx));
            start = *end;
        }
        if start < self.content.len() {
            body = body.child(self.markdown(start..self.content.len(), window, cx));
        }
        body
    }

    fn markdown(
        &self,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut App,
    ) -> TextView {
        let key = SharedString::from(format!("{}:text:{}", self.body_id, range.start));
        let source = &self.content[range];
        let body = window.use_keyed_state(key, cx, |_, cx| {
            TextViewState::markdown(source.trim_start_matches('\n'), cx)
        });
        TextView::new(&body).selectable(true)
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
            "user" => v_flex().items_end().child(
                v_flex()
                    .min_w_0()
                    .max_w(relative(0.88))
                    .px_4()
                    .py_3()
                    .rounded(px(10.))
                    .bg(colors.muted)
                    .child(self.body(host, window, cx)),
            ),
            _ => {
                let mut archive = v_flex().gap_2();
                if let Some(process) = &self.process {
                    archive = archive.child(process.clone());
                } else {
                    archive = archive.child(
                        div()
                            .text_xs()
                            .text_color(colors.muted_fg)
                            .child(crate::process_surface::completion_label(self.duration)),
                    );
                }
                archive = if self.content.is_empty() && self.pictures.is_empty() {
                    archive.child(div().text_color(colors.muted_fg).child("本次对话已完成"))
                } else {
                    archive.child(self.body(host, window, cx))
                };
                v_flex()
                    .gap_3()
                    .child(crate::working_mark::identity(agent, cx))
                    .child(archive)
            }
        };
        let body = if self.clock.is_empty() {
            body
        } else {
            let mut timed = v_flex().gap_2().min_w_0();
            if self.role() == "user" {
                timed = timed.items_end();
            }
            timed.child(body).child(self.timestamp(colors))
        };
        body.min_w_0()
            .text_size(px(14.))
            .line_height(relative(1.55))
    }

    fn timestamp(&self, colors: Colors) -> Div {
        div()
            .text_size(px(11.))
            .line_height(relative(1.))
            .text_color(colors.muted_fg.opacity(0.7))
            .child(self.clock.clone())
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
