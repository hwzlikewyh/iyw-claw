use super::{route_groups::status_badge, routes::*, *};
use gpui_kit::component::{Icon, IconName};

const CHANNEL_KEY: &str = "gateway-channel";

impl ModelPicker {
    pub(super) fn channels_open(&self) -> bool {
        self.behavior.as_deref() == Some(CHANNEL_KEY)
    }

    pub(super) fn channel_info(&self, model: &Model, cx: &App) -> Option<(Health, Option<String>)> {
        let owner = self.owner.upgrade()?;
        let controls = &owner.read(cx).controls;
        let options = controls.catalogs.get(&self.scope.0)?.routes.models.get(&model.id)?;
        let selected = controls.routes.channel(options).map(|channel| channel.name.clone());
        Some((options.health, selected))
    }

    pub(super) fn channel_selector(&self, model: &Model, cx: &Context<Self>) -> Option<Button> {
        let (_, channel) = self.channel_info(model, cx)?;
        let title = channel.as_deref().unwrap_or("默认");
        let c = Colors::get(cx);
        let open = self.channels_open();
        Some(
            Button::new("model-channel")
                .accessibility_label(format!("渠道：{title}"))
                .aria_expanded(open)
                .flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap_2()
                .rounded(px(8.))
                .px_2()
                .py(px(10.))
                .text_sm()
                .when(open, |b| b.bg(c.muted))
                .hover(move |b| b.bg(c.muted))
                .child(div().flex_shrink_0().text_color(amber(c)).font_weight(FontWeight::SEMIBOLD).child("渠道"))
                .child(
                    h_flex()
                        .gap_1()
                        .min_w_0()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(div().min_w_0().truncate().child(title.to_owned()))
                        .child(Icon::new(IconName::ChevronRight).size(rems(0.875)).text_color(c.muted_fg)),
                )
                .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
                .on_click(cx.listener(|s, _, _, cx| {
                    s.behavior = (!s.channels_open()).then(|| CHANNEL_KEY.into());
                    if s.channels_open() { s.stack_scroll.scroll_to_bottom(); }
                    cx.notify();
                })),
        )
    }

    pub(super) fn channel_choices(&self, model: &Model, cx: &Context<Self>) -> Option<Div> {
        let owner = self.owner.upgrade()?;
        let controls = &owner.read(cx).controls;
        let state = &controls.routes;
        let options = controls.catalogs.get(&self.scope.0)?.routes.models.get(&model.id)?;
        let selected = state.channel(options);
        let c = Colors::get(cx);
        let compact = controls.compact;
        let hint = if compact { "默认由后端自动选择渠道" } else { "选择渠道，不选就是默认，由后端自动挑选" };
        let mut list = v_flex().id("model-channel-options").max_h(rems(20.)).overflow_y_scroll().child(
            div()
                .px(px(6.))
                .py_1()
                .text_size(px(11.))
                .text_color(c.muted_fg)
                .child(hint),
        );
        let default = format!("默认倍率 {}", price(options.default_multiplier));
        let full = format!("由后端自动选择渠道 · {default}");
        let label = if compact { default } else { full.clone() };
        list = list.child(self.channel_button((0, None, label), (selected.is_none(), state.saving, full), cx));
        for (index, channel) in options.channels.iter().enumerate() {
            let active = selected.is_some_and(|ch| ch.id == channel.id);
            let latency = channel.latency.map(|ms| ms.to_string()).unwrap_or_else(|| "—".into());
            let price = price(channel.multiplier);
            let full = format!("延迟 {latency} ms · 倍率 {price}");
            let label = if compact { format!("{latency} ms · {price}") } else { full.clone() };
            list = list.child(self.channel_button((index + 1, Some(channel), label), (active, state.saving, full), cx));
        }
        Some(behavior::surface(c).rounded(px(16.)).border_color(amber(c).opacity(0.3))
            .w(rems(18.)).p(px(6.)).child(list))
    }

    fn channel_button(
        &self,
        (index, channel, detail): (usize, Option<&Channel>, String),
        (active, saving, full): (bool, bool, String),
        cx: &Context<Self>,
    ) -> Button {
        let c = Colors::get(cx);
        let name = channel.map_or("默认", |ch| &ch.name);
        let disabled = channel.is_some_and(|ch| ch.status == Health::Bad);
        let id = channel.map(|ch| ch.id.clone());
        let hint = match channel {
            Some(channel) => format!("{name} · {} · {full}", channel.status.label()),
            None => format!("{name} · {full}"),
        };
        let weight = if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM };
        Button::new(("channel-choice", index))
            .accessibility_label(hint.clone())
            .selected(active)
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .flex()
            .items_center()
            .w_full()
            .flex_shrink_0()
            .gap_2()
            .px(px(6.))
            .py(px(6.))
            .rounded(px(8.))
            .disabled(disabled || saving)
            .when(disabled, |b| b.opacity(0.5))
            .hover(move |b| b.bg(c.muted))
            .when(active, |b| b.bg(c.muted))
            .child(channel_radio(active, c))
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(div().truncate().text_size(px(13.)).line_height(px(18.)).font_weight(weight).child(name.to_owned()))
                    .child(div().truncate().text_size(px(11.)).line_height(px(16.)).text_color(c.muted_fg).child(detail)),
            )
            .children(channel.map(|ch| channel_status(ch.status, c)))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |s, _, w, cx| {
                s.choose_route(Choice { group: None, channel: id.clone() }, w, cx);
            }))
    }
}

fn channel_radio(active: bool, c: Colors) -> Div {
    h_flex().size_4().flex_shrink_0().justify_center().rounded_full().border_1()
        .border_color(if active { amber(c) } else { c.border })
        .when(active, |v| v.child(div().size_2().rounded_full().bg(amber(c))))
}

fn channel_status(health: Health, c: Colors) -> Div {
    let color: Hsla = match health {
        Health::Ok => rgb(if c.dark { 0x6ee7b7 } else { 0x065f46 }).into(),
        Health::Warn => amber(c),
        Health::Bad => c.danger(),
        Health::Off => c.muted_fg,
    };
    status_badge(health, c).px(px(6.)).bg(color.opacity(0.10)).text_color(color)
}

fn price(value: Option<f64>) -> String {
    value.map(multiplier).unwrap_or_else(|| "—".into())
}
