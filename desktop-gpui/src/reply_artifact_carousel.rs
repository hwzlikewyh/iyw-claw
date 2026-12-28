use super::*;
use crate::gallery_wheel::GalleryWheel;
use gpui_kit::{
    assets::IconName,
    base::{Button, ElementExt},
};

const STEP_GAP: f32 = 8.;
pub(super) const FILE_WIDTH: f32 = 192.;
const NARROW_WIDTH: f32 = 640.;
const NARROW_IMAGE: f32 = 80.;
const WIDE_IMAGE: f32 = 96.;

#[derive(Default)]
struct Position {
    wheel: GalleryWheel,
    index: usize,
    width: f32,
}

#[derive(Clone, Copy)]
struct Layout {
    size: f32,
    images: bool,
    total: usize,
    range: (usize, usize),
    offset: f32,
}

impl Layout {
    fn new((size, count, images): (f32, usize, bool), pos: &Position) -> Self {
        let step = size + STEP_GAP;
        let width = if pos.width > 0. {
            pos.width
        } else {
            size + if images { STEP_GAP } else { 0. }
        };
        let padding = if images { STEP_GAP } else { 0. };
        let overflow = (count as f32 * step - STEP_GAP + padding - width).max(0.);
        let total = (overflow / step).ceil() as usize + 1;
        let left = ((pos.index.min(total - 1) as f32) * step).min(overflow);
        let first = (left / step).floor() as usize;
        let offset = first as f32 * step - left + padding * 0.5;
        let last = (first + ((width - offset) / step).ceil() as usize).min(count);
        Self {
            size,
            images,
            total,
            range: (first, last),
            offset,
        }
    }
}

impl Position {
    fn step(&mut self, direction: isize, total: usize, cx: &mut Context<Self>) {
        let current = self.index.min(total - 1);
        self.index = current.saturating_add_signed(direction).min(total - 1);
        if current != self.index {
            cx.notify();
        }
    }
}

impl Workspace {
    pub(super) fn artifact_carousel(
        &self,
        (items, images): (&[&Artifact], bool),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let first = items[0].id as usize;
        let viewport = f32::from(w.viewport_size().width);
        let size = match (images, viewport < NARROW_WIDTH) {
            (false, _) => FILE_WIDTH,
            (true, true) => NARROW_IMAGE,
            (true, false) => WIDE_IMAGE,
        };
        let key = ("reply-position", first);
        let state = w.use_keyed_state(key, cx, |_, _| Position::default());
        let layout = Layout::new((size, items.len(), images), state.read(cx));
        let ids: std::rc::Rc<[i64]> = if images {
            items.iter().map(|a| a.id).collect()
        } else {
            Default::default()
        };
        let mut row = h_flex()
            .items_stretch()
            .gap(px(STEP_GAP))
            .relative()
            .left(px(layout.offset));
        for item in &items[layout.range.0..layout.range.1] {
            row = if layout.images {
                row.child(self.remote_tile((item, layout.size, ids.clone()), w, cx))
            } else {
                row.child(self.reply_artifact_tile(item, w, cx))
            };
        }
        let mut body = v_flex().w_full().min_w_0().pb_1();
        if layout.total > 1 {
            body = body.child(controls(&state, layout.total, cx));
        }
        scroll_region(body, row, (state, layout.total))
    }
}

fn scroll_region(body: Div, row: Div, (state, total): (Entity<Position>, usize)) -> Div {
    let watch = state.clone();
    let strip = div()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .child(row)
        .on_prepaint(move |bounds, w, cx| {
            let width = f32::from(bounds.size.width);
            if width > 0. && (watch.read(cx).width - width).abs() > 0.5 {
                w.on_next_frame(move |_, cx| {
                    watch.update(cx, |p, cx| {
                        p.width = width;
                        cx.notify();
                    });
                });
            }
        });
    body.child(strip).on_scroll(move |event, _, cx| {
        if total < 2 {
            return;
        }
        state.update(cx, |pos, cx| {
            if let Some(direction) = pos.wheel.direction(event) {
                cx.stop_propagation();
                pos.step(direction, total, cx);
            }
        });
    })
}

fn controls(state: &Entity<Position>, total: usize, cx: &App) -> Div {
    let index = state.read(cx).index.min(total - 1);
    let c = Colors::get(cx);
    let button = |previous: bool| {
        let (id, key, icon, disabled, step) = if previous {
            (
                "reply-previous",
                "imageViewerPrevious",
                IconName::ChevronLeft,
                index == 0,
                -1,
            )
        } else {
            (
                "reply-next",
                "imageViewerNext",
                IconName::ChevronRight,
                index + 1 >= total,
                1,
            )
        };
        let label = crate::native_language::active_catalog()["Folder"]["chat"]["messageList"][key]
            .as_str()
            .unwrap_or_default();
        let target = state.clone();
        Button::new((id, state.entity_id()))
            .accessibility_label(label)
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(label).build(w, cx))
            .size_8()
            .rounded_full()
            .flex()
            .justify_center()
            .items_center()
            .disabled(disabled)
            .styles(|s| s.disabled(|v| v.opacity(0.5)))
            .hover(move |v| v.bg(c.muted))
            .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
            .child(Icon::from(icon).size_4())
            .on_click(move |_, _, cx| target.update(cx, |pos, cx| pos.step(step, total, cx)))
    };
    h_flex()
        .justify_end()
        .gap_1()
        .child(button(true))
        .child(button(false))
}

impl Workspace {
    fn remote_tile(
        &self,
        (item, size, ids): (&Artifact, f32, std::rc::Rc<[i64]>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use gpui_kit::component::menu::ContextMenuExt;
        let c = Colors::get(cx);
        let title = item.display_name.clone();
        let id = item.id;
        let owner = cx.weak_entity();
        let group = ids.clone();
        let image = if let Some(api) = self.api.clone() {
            crate::artifact_thumbnail::tile((item.thumbnail_key(), &item.path, Some(api)), w, cx)
        } else {
            Icon::from(IconName::Image).size_6().into_any_element()
        };
        Button::new(("reply-photo", id as usize))
            .accessibility_label(title.clone())
            .tooltip(move |w, cx| {
                gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(w, cx)
            })
            .size(px(size))
            .p_1()
            .flex_shrink_0()
            .flex()
            .justify_center()
            .items_center()
            .rounded(px(8.))
            .overflow_hidden()
            .border_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.25))
            .text_color(c.muted_fg)
            .hover(move |v| v.bg(c.muted))
            .focus_visible(move |v| v.border_color(c.primary))
            .child(image)
            .on_click(cx.listener(move |s, _, w, cx| s.select_reply_image((id, &ids), w, cx)))
            .context_menu(move |menu, _, cx| {
                remote_menu(menu, (owner.clone(), id, group.clone()), cx)
            })
    }
}

fn remote_menu(
    mut menu: gpui_kit::component::menu::PopupMenu,
    (owner, id, group): (WeakEntity<Workspace>, i64, std::rc::Rc<[i64]>),
    cx: &mut App,
) -> gpui_kit::component::menu::PopupMenu {
    use gpui_kit::component::menu::PopupMenuItem;
    let Some(view) = owner.upgrade() else {
        return menu;
    };
    let Some(item) = view
        .read(cx)
        .reply_artifacts
        .items
        .iter()
        .find(|a| a.id == id)
        .cloned()
    else {
        return menu;
    };
    let Some(api) = view.read(cx).api.clone() else {
        return menu;
    };
    let operations = view.update(cx, |s, cx| {
        s.reply_artifacts
            .operations
            .get_or_insert_with(|| cx.new(|cx| ArtifactOperations::new(api, owner.clone(), cx)))
            .clone()
    });
    menu = menu.item(
        PopupMenuItem::new("预览")
            .icon(Icon::from(IconName::Eye))
            .on_click(move |_, w, cx| {
                let _ = owner.update(cx, |s, cx| s.select_reply_image((id, &group), w, cx));
            }),
    );
    operations.update(cx, |ops, cx| {
        let menu = ops.menu(menu, item.clone(), cx);
        ops.channel_menu(menu, item, cx)
    })
}
