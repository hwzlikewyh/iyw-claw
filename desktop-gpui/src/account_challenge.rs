use super::*;
use crate::{
    account_puzzle::{Layers, Puzzle, CROP_WIDTH, HEIGHT, MAX_POSITION, WIDTH},
    dialog_controls::text,
};
use gpui_kit::{
    base::{
        slider::{SliderEvent, SliderState},
        Slider, SliderIndicator, SliderTrack,
    },
    component::{h_flex, v_flex},
};

pub(super) struct Challenge {
    pub id: String,
    slider: Entity<SliderState>,
    focus: FocusHandle,
    layers: Option<Layers>,
    failed: bool,
    loading: bool,
    pointer: Rc<Cell<bool>>,
}

impl Login {
    pub(super) fn install_challenge(
        &mut self,
        data: &Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(puzzle) = serde_json::from_value::<Puzzle>(data.clone()) else {
            self.error = "验证图片加载失败，请点击刷新重试".into();
            return;
        };
        let id = puzzle.id.clone();
        let expected = id.clone();
        let slider = cx.new(|_| SliderState::new().min(0.).max(MAX_POSITION).step(1.));
        let pointer = Rc::new(Cell::new(false));
        let mouse = pointer.clone();
        cx.subscribe_in(&slider, w, move |form, _, event: &SliderEvent, w, cx| {
            if !form.challenge.as_ref().is_some_and(|c| c.id == expected) {
                return;
            }
            if let SliderEvent::Release(value) = event {
                if mouse.replace(false) {
                    form.verify(value.end().round() as u32, w, cx);
                }
            }
            cx.notify();
        })
        .detach();
        self.challenge = Some(Challenge {
            id: id.clone(),
            slider,
            focus: cx.focus_handle(),
            layers: None,
            failed: false,
            loading: true,
            pointer,
        });
        let renderer = cx.svg_renderer();
        let scale = w.scale_factor();
        cx.spawn(async move |view, cx| {
            let layers = cx
                .background_executor()
                .spawn(async move { puzzle.render(renderer, scale) })
                .await;
            let _ = view.update(cx, |s, cx| {
                if let Some(c) = s.challenge.as_mut().filter(|c| c.id == id) {
                    c.loading = false;
                    c.layers = layers.ok();
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(super) fn challenge_rejected(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.challenge {
            c.failed = true;
            c.pointer.set(false);
            c.slider.update(cx, |s, cx| s.set_value(0., w, cx));
        }
    }
    pub(super) fn cancel_challenge(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = self.challenge.take() {
            let api = self.api.clone();
            cx.background_executor()
                .spawn(async move {
                    let _ = api.auth("image_captcha_cancel", json!({"challengeId":c.id}));
                })
                .detach();
        }
        self.error.clear();
        cx.notify();
    }
    fn puzzle_track(&self, c: &Challenge, cx: &Context<Self>) -> Div {
        let disabled = self.busy || c.layers.is_none();
        let position = c.slider.read(cx).value().end();
        let thumb = div()
            .absolute()
            .left(relative(position / MAX_POSITION))
            .top_0()
            .ml(px(-18.))
            .size(px(36.))
            .rounded(px(8.))
            .bg(self.colors.primary)
            .shadow_sm();
        let indicator = SliderIndicator::new(&c.slider)
            .relative()
            .h(px(36.))
            .w_full()
            .child(thumb);
        let track = SliderTrack::new(&c.slider)
            .disabled(disabled)
            .absolute()
            .inset_0()
            .px(px(18.))
            .flex()
            .items_center()
            .child(indicator);
        let label = if self.busy {
            "正在处理安全验证…"
        } else if c.failed {
            "未通过，请重新拖动或换图"
        } else {
            "向右拖动，完成拼图"
        };
        let slider = Slider::new(&c.slider)
            .disabled(disabled)
            .track_focus(&c.focus)
            .accessibility_label("向右拖动，完成拼图")
            .relative()
            .size_full()
            .child(
                h_flex()
                    .justify_center()
                    .size_full()
                    .gap(px(8.))
                    .text_color(self.colors.muted_fg)
                    .child(if self.busy && !cx.reduce_motion() {
                        gpui_kit::component::spinner::Spinner::new().into_any_element()
                    } else {
                        gpui_kit::component::Icon::default()
                            .data(include_bytes!("../assets/account/ArrowRight.svg"))
                            .size(px(12.))
                            .into_any_element()
                    })
                    .text_size(px(11.))
                    .child(text(label)),
            )
            .child(track);
        let focus = c.focus.clone();
        let pointer = c.pointer.clone();
        div()
            .relative()
            .w_full()
            .h(px(40.))
            .bg(self.colors.background)
            .border_1()
            .border_color(self.colors.border)
            .rounded(px(10.))
            .capture_any_mouse_down(move |e, w, cx| {
                if e.button == MouseButton::Left && !disabled {
                    pointer.set(true);
                    w.focus(&focus, cx);
                }
            })
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if let Some(c) = &s.challenge {
                    c.pointer.set(false);
                }
                if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                    w.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .capture_key_up(cx.listener(|s, e: &KeyUpEvent, w, cx| {
                if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                    w.prevent_default();
                    cx.stop_propagation();
                    if let Some(c) = &s.challenge {
                        let p = c.slider.read(cx).value().end();
                        s.verify(p.round() as u32, w, cx);
                    }
                }
            }))
            .child(slider)
    }
    pub(super) fn challenge_panel(&self, c: &Challenge, cx: &Context<Self>) -> Div {
        let phase = c.slider.read(cx).value().end() / WIDTH;
        let pic = div()
            .relative()
            .w_full()
            .aspect_ratio(WIDTH / HEIGHT)
            .rounded(px(10.))
            .bg(self.colors.muted)
            .overflow_hidden();
        let pic = match &c.layers {
            Some(l) => pic
                .child(img(l.background.clone()).absolute().inset_0().size_full())
                .child(
                    img(l.piece.clone())
                        .absolute()
                        .left(relative(phase))
                        .top_0()
                        .h_full()
                        .w(relative(CROP_WIDTH / WIDTH)),
                ),
            None => pic.child(div().text_center().text_xs().child(text(if c.loading {
                "加载中…"
            } else {
                "验证图片加载失败，请点击刷新重试"
            }))),
        };
        let muted = self.colors.muted;
        let action = |name: &'static str, label: &'static str, svg: &'static [u8]| {
            gpui_kit::base::Button::new(name)
                .accessibility_label(label)
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(label).build(w, cx))
                .size(px(24.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .disabled(self.busy)
                .child(gpui_kit::component::Icon::default().data(svg).size(px(12.)))
                .hover(move |b| b.bg(muted))
        };
        let actions = h_flex()
            .gap(px(4.))
            .child(
                action(
                    "refresh-image",
                    "换一张验证图片",
                    include_bytes!("../assets/account/RefreshCw.svg"),
                )
                .on_click(cx.listener(|s, _, w, cx| s.send_code(w, cx))),
            )
            .child(
                action(
                    "cancel-image",
                    "取消",
                    include_bytes!("../assets/dialog/X.svg"),
                )
                .on_click(cx.listener(|s, _, _, cx| s.cancel_challenge(cx))),
            );
        let heading = h_flex()
            .gap(px(8.))
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .child(
                gpui_kit::component::Icon::default()
                    .data(include_bytes!("../assets/account/ShieldCheck.svg"))
                    .size(px(14.))
                    .text_color(self.colors.primary),
            )
            .child(text("请完成安全验证"));
        v_flex()
            .p(px(12.))
            .gap(px(12.))
            .rounded(px(14.))
            .border_1()
            .border_color(self.colors.primary.opacity(0.15))
            .bg(self
                .colors
                .background
                .blend(self.colors.primary.opacity(0.025)))
            .child(h_flex().justify_between().child(heading).child(actions))
            .child(
                v_flex().w_full().items_center().child(
                    v_flex()
                        .w_full()
                        .max_w(px(WIDTH))
                        .gap(px(12.))
                        .child(pic)
                        .child(self.puzzle_track(c, cx))
                        .child(
                            div()
                                .mt(px(-4.))
                                .text_center()
                                .text_color(self.colors.muted_fg)
                                .text_size(px(10.))
                                .child(text(
                                    "完成后自动发送短信。也可用方向键调整，按 Enter 验证。",
                                )),
                        ),
                ),
            )
    }
}
