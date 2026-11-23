use crate::{home::Home, workspace::Workspace};
use gpui_kit::{
    base::{resize_handle, HandleEdge},
    *,
};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, path::PathBuf, rc::Rc};

const MIN_WIDTH: f32 = 200.;
const MAX_WIDTH: f32 = 900.;
const DEFAULT_WIDTH: f32 = 280.;
const MIN_CENTER: f32 = 420.;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct PanelState {
    width: f32,
    is_open: bool,
}

fn file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("iyw-claw-gpui-workspace").join("sidebar.json"))
}

impl Home {
    pub fn restore_sidebar(w: &Window) -> Self {
        let saved: Option<PanelState> = file()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok());
        let initial = std::env::var("IYW_GPUI_SIDEBAR_WIDTH")
            .ok()
            .and_then(|v| v.parse().ok());
        let width = saved
            .as_ref()
            .map(|s| s.width)
            .or(initial)
            .filter(|n| n.is_finite())
            .unwrap_or(DEFAULT_WIDTH);
        Self {
            independent: true,
            sidebar_width: width.clamp(MIN_WIDTH, MAX_WIDTH),
            collapsed: f32::from(w.viewport_size().width) < 768.
                || saved.is_some_and(|s| !s.is_open),
            ..Default::default()
        }
    }

    pub fn shown_width(&self, w: &Window) -> f32 {
        self.sidebar_width.min(max_width(w))
    }

    fn save_sidebar(&self) -> std::io::Result<()> {
        let Some(path) = file() else { return Ok(()) };
        let state = PanelState {
            width: self.sidebar_width,
            is_open: !self.collapsed,
        };
        let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(path.parent().expect("sidebar settings directory"))?;
        let bytes = serde_json::to_vec(&state)?;
        if let Err(error) =
            std::fs::write(&temporary, bytes).and_then(|_| std::fs::rename(&temporary, path))
        {
            let _ = std::fs::remove_file(temporary);
            return Err(error);
        }
        Ok(())
    }
}
fn max_width(w: &Window) -> f32 {
    (f32::from(w.viewport_size().width) - MIN_CENTER).clamp(MIN_WIDTH, MAX_WIDTH)
}

#[derive(Clone)]
struct SidebarDrag(Rc<Cell<f32>>);
impl Render for SidebarDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Workspace {
    pub(crate) fn save_sidebar(&mut self) {
        if let Err(error) = self.home.save_sidebar() {
            self.status = format!("保存侧边栏宽度失败：{error}");
        }
        self.home.resizing = false;
    }

    pub(crate) fn resize_edge(&self, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let width = self.home.shown_width(w);
        let gap = self.home.resize_grab_offset.clone();
        let drag = SidebarDrag(gap.clone());
        let focus = self.resize_focus.clone();
        let muted = crate::appearance::Colors::get(cx).primary.opacity(0.45);
        resize_handle("sidebar-edge", Axis::Horizontal)
            .inside(HandleEdge::Trailing)
            .track_focus(&self.resize_focus)
            .tab_stop(true)
            .role(Role::Splitter)
            .aria_label("调整侧边栏宽度")
            .with_appearance(Rc::new(move |state, _, _| {
                state.is_active().then(|| {
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(px(2.))
                        .bg(muted)
                        .into_any_element()
                })
            }))
            .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                gap.set(width - f32::from(e.position.x));
                w.focus(&focus, cx);
            })
            .on_drag(drag, |v, _, _, cx| cx.new(|_| v.clone()))
            .on_drag_move(cx.listener(|s, e: &DragMoveEvent<SidebarDrag>, w, cx| {
                let next = (f32::from(e.event.position.x) + e.drag(cx).0.get())
                    .round()
                    .clamp(MIN_WIDTH, max_width(w));
                if (next - s.home.sidebar_width).abs() >= 1. {
                    s.home.sidebar_width = next;
                    s.home.resizing = true;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| {
                    if s.home.resizing {
                        s.save_sidebar();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, _| {
                    if s.home.resizing {
                        s.save_sidebar();
                    }
                }),
            )
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                let limit = max_width(w);
                let step = if e.keystroke.modifiers.shift {
                    limit
                } else {
                    f32::from(w.viewport_size().width) * 0.1
                };
                let width = match e.keystroke.key.as_str() {
                    "left" => s.home.shown_width(w) - step,
                    "right" => s.home.shown_width(w) + step,
                    "home" => MIN_WIDTH,
                    "end" => limit,
                    _ => return,
                };
                s.home.sidebar_width = width.round().clamp(MIN_WIDTH, limit);
                s.save_sidebar();
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }))
    }
}
