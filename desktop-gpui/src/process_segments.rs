use super::*;

pub(super) const BATCH: usize = 4;
pub(super) fn history_cutoff(count: usize) -> usize {
    count.saturating_sub(BATCH) / BATCH * BATCH
}

pub(super) fn ranges(rows: &[Row]) -> Vec<Range<usize>> {
    let mut groups: Vec<Range<usize>> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let attach = groups.last().is_some_and(|r| {
            let prior = &rows[r.end - 1].data;
            !row.data.compaction
                && !prior.compaction
                && ((!row.data.text() && !row.data.thinking())
                    || (prior.thinking() && row.data.text()))
        });
        if attach {
            groups.last_mut().unwrap().end = index + 1;
        } else {
            groups.push(index..index + 1);
        }
    }
    groups
}

pub(super) fn label(rows: &[Row]) -> String {
    let label = summary(rows);
    let count = rows.iter().filter(|r| r.data.call()).count();
    if count > 0 {
        format!("{label}　已执行 {count} 项操作")
    } else {
        label
    }
}

pub(super) fn summary(rows: &[Row]) -> String {
    let text = |thinking: bool| {
        rows.iter()
            .find(|r| {
                if thinking {
                    r.data.thinking()
                } else {
                    r.data.text()
                }
            })
            .map(|r| shorten(&crate::summary_text::first_line(&r.data.detail), 52))
    };
    if let Some(s) = text(false) {
        return s;
    }
    let mut titles = Vec::new();
    for row in rows.iter().filter(|r| r.data.call()) {
        let title = &row.data.title;
        if !titles.contains(&title) {
            titles.push(title);
        }
        if titles.len() == 2 {
            break;
        }
    }
    if !titles.is_empty() {
        let limit = if titles.len() == 1 { 52 } else { 24 };
        return titles
            .iter()
            .map(|s| shorten(s, limit))
            .collect::<Vec<_>>()
            .join(" · ");
    }
    text(true).unwrap_or_else(|| "执行记录".into())
}

fn shorten(text: &str, limit: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > limit {
        format!("{}…", text.chars().take(limit - 1).collect::<String>())
    } else {
        text
    }
}

impl ProcessSurface {
    pub(super) fn group(
        &mut self,
        range: Range<usize>,
        label: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let key = self.rows[range.clone()]
            .iter()
            .find(|r| r.data.call())
            .unwrap_or(&self.rows[range.start])
            .data
            .key
            .clone();
        let failed = self.preferences.is_some_and(|p| p.auto_open_errors)
            && self.rows[range.clone()]
                .iter()
                .any(|r| r.data.status == "failed");
        if !self.groups.contains_key(&key) {
            let previous = self.rows[range.clone()]
                .iter()
                .find_map(|r| self.groups.remove(&r.data.key));
            self.groups
                .insert(key.clone(), previous.unwrap_or_else(|| Fold::new(failed)));
        }
        let fold = self.groups.get_mut(&key).unwrap();
        if fold.sample(cx.reduce_motion() || !w.is_visible()) {
            w.request_animation_frame();
        }
        let show = fold.height > 0. || fold.open;
        let trigger = self.group_trigger((&key, &label, range.clone()), w, cx);
        let mut body = v_flex().min_w_0().w_full().child(trigger);
        if show {
            let items = self.list(range, w, cx).pb(px(10.));
            body = body.child(
                self.groups[&key].content(SharedString::from(format!("group-body:{key}")), items),
            );
        }
        body
    }
    fn group_trigger(
        &self,
        (key, label, range): (&str, &str, Range<usize>),
        w: &Window,
        cx: &Context<Self>,
    ) -> gpui_kit::base::Button {
        let toggle_key = key.to_owned();
        let fold = &self.groups[key];
        let (summary, count) = group_label(label);
        let running = self.rows[range.clone()]
            .iter()
            .filter(|r| matches!(r.data.status.as_str(), "pending" | "in_progress"))
            .count();
        fold_button(SharedString::from(format!("group:{key}")), &label, cx)
            .w_full()
            .gap(px(7.))
            .text_size(px(13.))
            .line_height(px(20.))
            .when(self.stage == Stage::Settled, |b| b.mb(px(6.)))
            .when(self.stage == Stage::Streaming, |b| b.py(px(2.)))
            .min_h(px(if f32::from(w.viewport_size().width) <= 640. {
                44.
            } else if self.stage == Stage::Streaming {
                28.
            } else {
                32.
            }))
            .child(
                crate::chrome::glyph(include_bytes!("../assets/sidebar/History.svg")).size(px(14.)),
            )
            .child(summary_label(summary))
            .when(!count.is_empty(), |b| {
                b.child(div().flex_shrink_0().text_xs().child(count.clone()))
            })
            .when(running > 0, |b| {
                b.child(running_status(running, cx.theme().primary))
            })
            .child(fold.arrow(12.))
            .on_click(cx.listener(move |s, _, _, cx| {
                if let Some(fold) = s.groups.get_mut(&toggle_key) {
                    fold.toggle();
                    cx.notify();
                }
            }))
    }
}
fn summary_label(text: &str) -> Div {
    div()
        .min_w_0()
        .max_w(rems(42.))
        .truncate()
        .child(text.to_owned())
}
fn group_label(label: &str) -> (&str, String) {
    if let Some((summary, count)) = label.rsplit_once('　') {
        return (summary, count.to_owned());
    }
    if let Some((summary, range)) = label
        .rsplit_once(" · ")
        .filter(|(_, range)| range.contains('–'))
    {
        return (summary, format!("· {range}"));
    }
    (label, String::new())
}
fn running_status(count: usize, color: Hsla) -> Div {
    div()
        .text_xs()
        .text_color(color)
        .child(format!("进行中 · {count}"))
}
