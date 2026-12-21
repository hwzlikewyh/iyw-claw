use super::*;

const HOVER_DELAY: Duration = Duration::from_millis(80);

pub(super) struct Picker {
    pub(super) target: Target,
    shot: Arc<RenderImage>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    viewport: Option<[f32; 2]>,
    focus: FocusHandle,
    hover: Option<Task<()>>,
    queued: Option<(Point<Pixels>, bool)>,
    selected: Option<Value>,
    failed: bool,
    picking: bool,
}

impl Browser {
    pub(super) fn begin_pick(
        &mut self,
        (target, shot): (Target, Arc<RenderImage>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        self.tools.picker = Some(Picker {
            target,
            shot,
            focus,
            bounds: Rc::default(),
            viewport: None,
            hover: None,
            queued: None,
            selected: None,
            failed: false,
            picking: false,
        });
        self.restore_page(cx);
    }

    pub(super) fn cancel_pick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.tools.dismiss(cx);
        self.restore_page(cx);
        self.address.update(cx, |field, cx| field.focus(w, cx));
    }

    fn hover_pick(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(p) = &mut self.tools.picker else {
            return;
        };
        if p.picking {
            return;
        }
        p.queued = Some((position, false));
        if p.hover.is_some() || self.tools.pending.is_some() {
            return;
        }
        p.hover = Some(cx.spawn(async move |browser, cx| {
            cx.background_executor().timer(HOVER_DELAY).await;
            let _ = browser.update(cx, |s, cx| {
                if let Some(p) = &mut s.tools.picker {
                    p.hover = None;
                }
                s.inspect_point(cx);
            });
        }));
    }

    fn inspect_point(&mut self, cx: &mut Context<Self>) {
        if self.tools.pending.is_some() {
            return;
        }
        let Some(p) = &mut self.tools.picker else {
            return;
        };
        let Some((position, pick)) = p.queued.take() else {
            return;
        };
        let bounds = p.bounds.get();
        let w = f32::from(bounds.size.width).max(1.);
        let h = f32::from(bounds.size.height).max(1.);
        let [vw, vh] = p.viewport.unwrap_or([w, h]);
        let x = f32::from(position.x - bounds.origin.x) * vw / w;
        let y = f32::from(position.y - bounds.origin.y) * vh / h;
        let action = if pick { Action::Pick } else { Action::Hover };
        let target = p.target.clone();
        self.run_tool(target, action, json!({"kind":"inspect","x":x,"y":y}));
        if pick {
            cx.notify();
        }
    }

    pub(super) fn inspect_result(
        &mut self,
        (action, data): (Action, Option<Value>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = &mut self.tools.picker else {
            return;
        };
        if action == Action::Pick {
            let Some(value) = data else {
                p.picking = false;
                p.failed = true;
                return;
            };
            let target = p.target.clone();
            self.tools.dismiss(cx);
            self.restore_page(cx);
            self.deliver_element((target, value), w, cx);
            return;
        }
        if let Some(value) = &data {
            if let Ok(size) = serde_json::from_value::<[f32; 2]>(value["viewport"].clone()) {
                if size.iter().all(|x| x.is_finite() && *x > 0.) {
                    p.viewport = Some(size);
                }
            }
        }
        p.selected = data;
        self.inspect_point(cx);
    }

    pub(in crate::browser_panel) fn picker_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let p = self.tools.picker.as_ref()?;
        let bounds = p.bounds.clone();
        let image = p.shot.clone();
        let base = canvas(
            move |b, _, _| bounds.set(b),
            move |b, _, w, _| {
                let _ = w.paint_image(b, b, Corners::all(px(0.)), image, 0, false);
            },
        )
        .size_full();
        let hint = if p.failed {
            "无法读取所选元素，请重试"
        } else if p.picking {
            "正在截取所选元素…"
        } else {
            "移动鼠标选择元素，点击加入对话，Esc 取消"
        };
        Some(
            div()
                .relative()
                .id("browser-picker")
                .size_full()
                .overflow_hidden()
                .aria_label("选择一个元素")
                .track_focus(&p.focus)
                .cursor(CursorStyle::Crosshair)
                .child(base)
                .children(p.highlight())
                .child(
                    div()
                        .absolute()
                        .bottom_2()
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .px_3()
                                .py_1p5()
                                .rounded_md()
                                .shadow_sm()
                                .text_xs()
                                .bg(cx.theme().background.opacity(0.95))
                                .child(hint),
                        ),
                )
                .on_mouse_move(
                    cx.listener(|s, e: &MouseMoveEvent, _, cx| s.hover_pick(e.position, cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|s, _, w, cx| s.cancel_pick(w, cx)),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|s, e: &MouseUpEvent, _, cx| {
                        let Some(p) = &mut s.tools.picker else { return };
                        if !p.picking {
                            p.picking = true;
                            p.failed = false;
                            p.queued = Some((e.position, true));
                            p.hover = None;
                            s.inspect_point(cx);
                        }
                    }),
                )
                .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "escape" {
                        s.cancel_pick(w, cx);
                        cx.stop_propagation();
                    }
                }))
                .into_any_element(),
        )
    }
}

impl Picker {
    pub(super) fn release(self, cx: &mut App) {
        cx.drop_image(self.shot, None);
    }
    fn highlight(&self) -> Option<Div> {
        let item = self.selected.as_ref()?;
        let [vw, vh] = self.viewport?;
        let [x, y, w, h] = serde_json::from_value::<[f32; 4]>(item["bounds"].clone()).ok()?;
        let title = format!("{} {:.0}×{:.0}", item["selector"].as_str()?, w, h);
        Some(
            div()
                .absolute()
                .left(relative(x / vw))
                .top(relative(y / vh))
                .w(relative(w / vw))
                .h(relative(h / vh))
                .border_1()
                .border_color(rgb(0x8b5cf6))
                .bg(rgba(0x8b5cf626))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .max_w(px(320.))
                        .truncate()
                        .bg(rgb(0x7c3aed))
                        .px_1()
                        .text_size(px(11.))
                        .text_color(white())
                        .child(title),
                ),
        )
    }
}
