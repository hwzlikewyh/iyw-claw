use crate::{appearance::Colors, workspace::Workspace};
use gpui_kit::{base::Button, component::v_flex, *};

const PREVIEW_LIMIT: usize = 400;
const MARKER_HEIGHT: f32 = 10.;
#[path = "message_nav_preview.rs"]
mod preview;
#[path = "message_nav_text.rs"]
mod text;

struct Entry {
    row: usize,
    label: SharedString,
    preview: String,
}

#[derive(Default)]
pub(crate) struct Navigation {
    hover: preview::Hover,
    entries: Vec<Entry>,
    active: usize,
    scroll: UniformListScrollHandle,
}

impl Navigation {
    pub(crate) fn rebuild<'a>(&mut self, rows: impl Iterator<Item = (&'a str, &'a str)>) {
        self.entries.clear();
        for (index, (role, content)) in rows.enumerate() {
            if role == "user" {
                let text = content.chars().take(PREVIEW_LIMIT).collect::<String>();
                let label = if text.is_empty() {
                    format!("消息 {}", self.entries.len() + 1)
                } else {
                    text
                };
                self.entries.push(Entry {
                    row: index + 1,
                    label: label.into(),
                    preview: String::new(),
                });
            } else if role == "assistant" {
                if let Some(entry) = self.entries.last_mut() {
                    let remaining = PREVIEW_LIMIT.saturating_sub(entry.preview.chars().count());
                    if remaining > 0 && !content.is_empty() {
                        if !entry.preview.is_empty() {
                            entry.preview.push('\n');
                        }
                        entry.preview.extend(
                            content
                                .chars()
                                .take(PREVIEW_LIMIT.saturating_sub(entry.preview.chars().count())),
                        );
                    }
                }
            }
        }
    }

    pub(crate) fn update_current(&mut self, row: usize, tail: bool) -> bool {
        let next = if tail {
            self.entries.len()
        } else {
            self.entries.partition_point(|entry| entry.row <= row)
        }
        .saturating_sub(1);
        if next == self.active {
            return false;
        }
        self.active = next;
        self.scroll.scroll_to_item(next, ScrollStrategy::Center);
        true
    }
}

impl Workspace {
    pub(crate) fn message_navigation(&self, w: &Window, cx: &Context<Self>) -> Div {
        let nav = &self.history.navigation;
        let count = nav.entries.len();
        if count == 0 {
            return div();
        }
        let list = uniform_list(
            "message-nav-list",
            count,
            cx.processor(|s, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|i| {
                        let entry = s.history.navigation.entries.get(i)?;
                        let label = entry.label.clone();
                        let row = entry.row;
                        let active = if s.reading_history {
                            i == s.history.navigation.active
                        } else {
                            i + 1 == s.history.navigation.entries.len()
                        };
                        Some(s.nav_marker((i, row, active), label, cx))
                    })
                    .collect()
            }),
        )
        .track_scroll(&nav.scroll)
        .w(px(40.))
        .h_full();
        v_flex()
            .absolute()
            .left(px(4.))
            .top(relative(0.25))
            .bottom(relative(0.25))
            .justify_center()
            .child(
                div()
                    .id("message-navigation")
                    .role(Role::Navigation)
                    .aria_label("历史消息导航")
                    .max_h(relative(1.))
                    .h(px((count as f32 * MARKER_HEIGHT).min(320.)))
                    .child(list),
            )
            .children(self.nav_card(w, cx))
    }

    fn nav_marker(
        &self,
        (index, row, active): (usize, usize, bool),
        label: SharedString,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let c = Colors::get(cx);
        let hovered = self.history.navigation.hover.row == Some(index);
        let bar = div()
            .h(px(2.))
            .w(px(if hovered {
                32.
            } else if active {
                20.
            } else {
                12.
            }))
            .flex_shrink_0()
            .rounded_full()
            .bg(if hovered {
                c.foreground.opacity(0.8)
            } else if active {
                c.foreground.opacity(0.7)
            } else {
                c.muted_fg.opacity(0.35)
            })
            .group_hover("message-marker", move |s| {
                s.w(px(32.)).bg(c.foreground.opacity(0.8))
            });
        let button = Button::new(("message-marker", index))
            .group("message-marker")
            .accessibility_label(label)
            .w(px(40.))
            .h(px(MARKER_HEIGHT))
            .pl(px(8.))
            .justify_start()
            .flex()
            .items_center()
            .child(bar)
            .on_click(cx.listener(move |s, _, _, cx| {
                s.history.layout.scroll_to(ListOffset {
                    item_ix: row,
                    offset_in_item: px(0.),
                });
                s.history.navigation.update_current(row, false);
                s.reading_history = true;
                cx.notify();
            }));
        self.marker_events(button, index, cx)
    }
}
