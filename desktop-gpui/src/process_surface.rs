use crate::{process_data::Step, process_fold::Fold};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    text::TextView,
    v_flex, ActiveTheme, Disableable, Icon, Sizable,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::{collections::HashMap, time::Duration};

struct Row {
    data: Step,
    fold: Fold,
}

impl Row {
    fn new(data: Step) -> Self {
        Self {
            data,
            fold: Fold::new(false),
        }
    }
}

pub struct ProcessSurface {
    rows: Vec<Row>,
    archive: Fold,
    segment: Fold,
    live: bool,
    duration_ms: Option<u64>,
}

pub fn completion_label(duration_ms: Option<u64>) -> String {
    let Some(ms) = duration_ms else {
        return "已完成".into();
    };
    let seconds = Duration::from_millis(ms).as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("已完成 {hours} 小时 {minutes} 分钟 {seconds} 秒")
    } else if minutes > 0 {
        format!("已完成 {minutes} 分钟 {seconds} 秒")
    } else {
        format!("已完成 {seconds} 秒")
    }
}

impl ProcessSurface {
    pub fn new(steps: Vec<Step>, live: bool, duration_ms: Option<u64>) -> Self {
        Self {
            rows: steps.into_iter().map(Row::new).collect(),
            archive: Fold::new(live),
            segment: Fold::new(live),
            live,
            duration_ms,
        }
    }

    pub fn sync(
        &mut self,
        steps: Vec<Step>,
        live: bool,
        duration_ms: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        if self.live == live
            && self.duration_ms == duration_ms
            && self.rows.iter().map(|row| &row.data).eq(steps.iter())
        {
            return;
        }
        let mut previous: HashMap<_, _> = self
            .rows
            .drain(..)
            .map(|row| (row.data.key.clone(), row))
            .collect();
        self.rows = steps
            .into_iter()
            .map(|data| {
                if let Some(mut row) = previous.remove(&data.key) {
                    row.data = data;
                    row
                } else {
                    Row::new(data)
                }
            })
            .collect();
        if self.live != live {
            self.archive = Fold::new(live);
            self.segment = Fold::new(live);
        }
        self.live = live;
        self.duration_ms = duration_ms;
        cx.notify();
    }

    fn toggle_row(&mut self, key: &str, cx: &mut Context<Self>) {
        if !(self.archive.open && self.segment.open) {
            return;
        }
        if let Some(row) = self.rows.iter_mut().find(|row| row.data.key == key) {
            row.fold.toggle();
            cx.notify();
        }
    }

    fn list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let immediate = cx.reduce_motion() || !window.is_visible();
        let interactive = self.archive.open && self.segment.open;
        let mut list = v_flex().gap_1();
        for (index, row) in self.rows.iter_mut().enumerate() {
            if row.fold.sample(immediate) {
                window.request_animation_frame();
            }
            let key = row.data.key.clone();
            let header = row_button(row, index, self.live, window, cx)
                .tab_stop(interactive && !row.data.detail.is_empty())
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_row(&key, cx)));
            let mut item = v_flex().child(header);
            if row.fold.height > 0. || row.fold.open {
                let details = TextView::markdown(("tool-detail", index), row.data.detail.clone())
                    .selectable(interactive && row.fold.open);
                item = item.child(row.fold.content(
                    ("tool-fold", index),
                    v_flex().pl(px(28.)).pr_2().pb(px(7.)).child(details),
                ));
            }
            list = list.child(item);
        }
        list
    }

    fn segment_label(&self) -> String {
        let mut names = Vec::new();
        let mut count = 0;
        for row in &self.rows {
            if row.data.key.starts_with("tool:") || row.data.key.starts_with("call:") {
                count += 1;
                if names.len() < 2 && !names.contains(&row.data.title.as_str()) {
                    names.push(&row.data.title);
                }
            }
        }
        if count == 0 {
            return "执行记录".into();
        }
        let max = if names.len() > 1 { 24 } else { 52 };
        let labels = names
            .into_iter()
            .map(|s| {
                if s.chars().count() > max {
                    format!("{}…", s.chars().take(max - 1).collect::<String>())
                } else {
                    s.to_owned()
                }
            })
            .collect::<Vec<_>>();
        format!("{}　已执行 {count} 项操作", labels.join(" · "))
    }

    fn segment(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let label = self.segment_label();
        let trigger = Button::new("process-segment")
            .ghost()
            .small()
            .justify_start()
            .px_0()
            .tab_stop(self.archive.open)
            .h(px(32.))
            .icon(
                crate::chrome::glyph(include_bytes!("../assets/sidebar/History.svg")).size(px(14.)),
            )
            .label(label)
            .child(self.segment.arrow(13.))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.archive.open {
                    this.segment.toggle();
                    cx.notify();
                }
            }));
        let mut group = v_flex().child(trigger);
        if self.segment.height > 0. || self.segment.open {
            let list = self.list(window, cx);
            group = group.child(self.segment.content("segment-content", list));
        }
        group
    }
}

impl Render for ProcessSurface {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.live {
            return self.list(window, cx);
        }
        let immediate = cx.reduce_motion() || !window.is_visible();
        if self.archive.sample(immediate) | self.segment.sample(immediate) {
            window.request_animation_frame();
        }
        let trigger = Button::new("process-record")
            .ghost()
            .small()
            .justify_start()
            .px_0()
            .h(px(28.))
            .label(completion_label(self.duration_ms))
            .child(self.archive.arrow(14.))
            .on_click(cx.listener(|this, _, _, cx| {
                this.archive.toggle();
                cx.notify();
            }));
        let mut result = v_flex().child(trigger);
        if self.archive.height > 0. || self.archive.open {
            let group = self.segment(window, cx);
            result = result.child(self.archive.content("archive-content", group));
        }
        result
    }
}

fn row_button(row: &Row, index: usize, live: bool, window: &Window, cx: &App) -> Button {
    let details = !row.data.detail.is_empty();
    let state = match row.data.status.as_str() {
        "failed" => Some(("失败", IconName::CircleAlert, rgb(0xb42318).into())),
        "pending" | "in_progress" if live => {
            Some(("进行中", IconName::LoaderCircle, cx.theme().primary))
        }
        "pending" | "in_progress" => Some(("等待处理", IconName::Clock3, rgb(0xa16207).into())),
        _ => None,
    };
    let title = row.data.title.clone();
    let accessible = state.as_ref().map_or_else(
        || title.clone(),
        |(status, _, _)| format!("{title} · {status}"),
    );
    let mut button = Button::new(("tool-step", index))
        .ghost()
        .small()
        .justify_start()
        .w_full()
        .px_0()
        .h_auto()
        .min_h(px(28.))
        .py(px(2.))
        .text_sm()
        .accessibility_label(accessible)
        .disabled(!details)
        .icon(Icon::from(row.data.icon()).size(px(14.)))
        .label(title)
        .when(details, |button| button.child(row.fold.arrow(13.)));
    if let Some((label, name, color)) = state {
        let icon = Icon::from(name).size(px(13.)).text_color(color);
        let glyph = if label == "进行中" && window.is_visible() && !cx.reduce_motion() {
            icon.with_animation(
                ("tool-working", index),
                Animation::new(Duration::from_millis(1800)).repeat(),
                |icon, phase| icon.transform(Transformation::rotate(percentage(phase))),
            )
            .into_any_element()
        } else {
            icon.into_any_element()
        };
        button = button.child(
            h_flex()
                .ml_auto()
                .gap_1()
                .text_xs()
                .text_color(color)
                .child(glyph)
                .child(label),
        );
    }
    button
}
