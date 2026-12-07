use super::view::{action, panel, quick_icon};
use super::*;
use gpui_kit::base::Button;
const ROW_GAP: f32 = 8.;
const ROW_WITH_PREVIEW: f32 = 68.;
const ROW_TITLE_ONLY: f32 = 42.;
const REORDER_MS: f32 = 180.;
#[derive(Clone)]
struct DragMessage {
    id: i32,
    title: String,
}
impl Render for DragMessage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        h_flex()
            .gap_2()
            .p_2()
            .rounded(px(10.))
            .bg(c.panel)
            .border_1()
            .border_color(c.primary)
            .child(quick_icon("GripVertical", 14.))
            .child(text(self.title.clone()))
    }
}
impl QuickMessages {
    pub(super) fn list_panel(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let header = h_flex()
            .p_3()
            .gap_2()
            .border_b_1()
            .border_color(c.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.field(&self.search, SEARCH, w, cx)),
            )
            .child(
                action("quick-new", "新建", true, c)
                    .disabled(self.pending.is_some())
                    .child(quick_icon("Plus", 14.))
                    .child(text("新建"))
                    .on_click(cx.listener(|s, _, w, cx| s.create(w, cx))),
            );
        let visible = self.visible(cx);
        let progress = self.reorder_progress(Instant::now());
        let moving = !visible.is_empty() && progress > 0. && w.is_visible() && !cx.reduce_motion();
        if moving {
            w.request_animation_frame();
        } else {
            self.motion = None;
        }
        let mut list = panel(c)
            .when(f32::from(w.viewport_size().width) >= 1024., |v| {
                v.rounded_r_none()
            })
            .child(header);
        if visible.is_empty() {
            let hint = if self.rows.is_empty() {
                "暂无快捷消息。点击“新建”创建一条。"
            } else {
                SEARCH
            };
            return list.child(
                h_flex()
                    .flex_1()
                    .px_4()
                    .justify_center()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text(hint)),
            );
        }
        let visible: std::collections::HashSet<_> = visible.into_iter().collect();
        let cards = self
            .rows
            .iter()
            .filter(|m| visible.contains(&m.id))
            .map(|m| self.card(m, self.offset(m.id, progress), cx));
        list = list.child(
            v_flex()
                .id("quick-cards")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.list_scroll)
                .p_2()
                .gap(px(ROW_GAP))
                .children(cards),
        );
        list
    }
    fn card(&self, m: &Message, shift: f32, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let id = m.id;
        let title = m.label().to_owned();
        let selected = self.selected == Some(id);
        let drag = DragMessage {
            id,
            title: title.clone(),
        };
        let handle = div()
            .id(("quick-grip", id as usize))
            .role(Role::Button)
            .aria_label(format!("拖拽排序快捷消息：{title}"))
            .flex_shrink_0()
            .cursor_grab()
            .rounded(px(4.))
            .p(px(2.))
            .text_color(c.muted_fg)
            .child(quick_icon("GripVertical", 14.))
            .when(self.pending.is_none(), |h| {
                h.on_drag(drag, |v, _, _, cx| cx.new(|_| v.clone()))
            });
        let info = v_flex()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .truncate()
                    .text_sm()
                    .line_height(px(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .when(m.title.is_empty(), |v| v.italic().text_color(c.muted_fg))
                    .child(text(title.clone())),
            )
            .when(!m.content.is_empty(), |v| {
                v.child(
                    div()
                        .truncate()
                        .mt(px(2.))
                        .line_height(px(16.))
                        .text_size(px(11.))
                        .text_color(c.muted_fg)
                        .child(text(
                            m.content.split_whitespace().collect::<Vec<_>>().join(" "),
                        )),
                )
            });
        Button::new(("quick-item", id as usize))
            .accessibility_label(title)
            .w_full()
            .flex_shrink_0()
            .h(px(if m.content.is_empty() {
                ROW_TITLE_ONLY
            } else {
                ROW_WITH_PREVIEW
            }))
            .relative()
            .top(px(shift))
            .rounded(px(10.))
            .border_1()
            .px(px(10.))
            .flex()
            .items_center()
            .gap_2()
            .justify_start()
            .bg(if selected {
                c.background.blend(c.primary.opacity(0.05))
            } else {
                c.panel
            })
            .border_color(if selected {
                c.primary.opacity(0.6)
            } else {
                c.border
            })
            .child(handle)
            .child(info)
            .on_click(cx.listener(move |s, _, w, cx| s.select(Some(id), w, cx)))
            .on_drop(cx.listener(move |s, d: &DragMessage, w, cx| s.reorder(d.id, id, w, cx)))
    }
    pub(super) fn apply_order(&mut self, order: &[i32], cx: &App) {
        let now = Instant::now();
        let mut old = self.positions(cx);
        let progress = self.reorder_progress(now);
        for (&id, position) in &mut old {
            *position += self.offset(id, progress);
        }
        let mut map: HashMap<_, _> = self.rows.drain(..).map(|m| (m.id, m)).collect();
        self.rows = order.iter().filter_map(|id| map.remove(id)).collect();
        let offsets: HashMap<_, _> = self
            .positions(cx)
            .into_iter()
            .filter_map(|(k, y)| old.get(&k).filter(|p| **p != y).map(|p| (k, p - y)))
            .collect();
        self.motion = (!offsets.is_empty() && !cx.reduce_motion()).then_some((now, offsets));
    }
    fn positions(&self, cx: &App) -> HashMap<i32, f32> {
        let visible: std::collections::HashSet<_> = self.visible(cx).into_iter().collect();
        let mut y = 0.;
        self.rows
            .iter()
            .filter(|m| visible.contains(&m.id))
            .map(|m| {
                let start = y;
                y += if m.content.is_empty() {
                    ROW_TITLE_ONLY
                } else {
                    ROW_WITH_PREVIEW
                };
                y += ROW_GAP;
                (m.id, start)
            })
            .collect()
    }
    fn reorder_progress(&self, now: Instant) -> f32 {
        self.motion.as_ref().map_or(0., |(start, _)| {
            let t = now.duration_since(*start).as_secs_f32() * 1000. / REORDER_MS;
            1. - gpui_kit::base::motion::Easing::EaseOut.sample(t.min(1.))
        })
    }

    fn offset(&self, id: i32, progress: f32) -> f32 {
        self.motion.as_ref().and_then(|(_, offsets)| offsets.get(&id)).copied().unwrap_or(0.) * progress
    }
}
