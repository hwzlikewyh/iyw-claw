use super::*;
use std::{collections::HashMap, sync::Arc};
#[path = "market_thumbnail.rs"]
mod thumbnail;
const ICON_LIMIT: usize = 4;
const PREVIOUS_ICON_BYTES: usize = 512 * 1024;
#[derive(Default)]
pub(super) struct Icons {
    images: HashMap<String, Option<Arc<Image>>>,
    pending: HashSet<String>,
    visible: Vec<String>,
    previous: Vec<String>,
}
impl Icons {
    // 切回上一页时复用小图标。缓存上限包含内联图片的 URL，不保留历史失败项。
    pub(super) fn remember_page(&mut self) {
        let mut spare = PREVIOUS_ICON_BYTES;
        self.previous.clear();
        for key in &self.visible {
            let Some(Some(image)) = self.images.get(key) else { continue };
            let bytes = key.len() + image.bytes.len();
            if bytes <= spare && self.previous.len() < PAGE_SIZES[0] {
                self.previous.push(key.clone());
                spare -= bytes;
            }
        }
    }
    pub(super) fn sync(
        &mut self,
        visible: &[&Item],
        (api, generation): (&Service, u64),
        cx: &mut Context<Market>,
    ) {
        let urls = visible.iter().filter_map(|i| i.icon.as_deref()).filter(|url| !url.is_empty());
        if !urls.clone().eq(self.visible.iter().map(String::as_str)) {
            self.visible = urls.clone().map(str::to_owned).collect();
            self.images.retain(|url, _| self.visible.contains(url) || self.previous.contains(url));
        }
        for url in urls {
            if self.pending.len() >= ICON_LIMIT {
                break;
            }
            if self.images.contains_key(url) || !self.pending.insert(url.to_owned()) {
                continue;
            }
            let api = api.clone();
            let url = url.to_owned();
            let task = url.clone();
            cx.spawn(async move |view, cx| {
                let result = cx.background_executor().spawn(async move {
                    api.account_image(&task).map(thumbnail::compact)
                }).await;
                let _ = view.update(cx, |s, cx| {
                    if s.generation != generation {
                        return;
                    }
                    s.icons.pending.remove(&url);
                    if s.icons.visible.contains(&url) {
                        s.icons.images.insert(url, result.ok());
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }
    pub(super) fn icon(&self, item: &Item, c: Colors) -> AnyElement {
        let loaded = item.icon.as_ref().and_then(|url| self.images.get(url)).and_then(Option::as_ref);
        if let Some(image) = loaded {
            return div()
                .size_6()
                .flex_shrink_0()
                .rounded_md()
                .overflow_hidden()
                .child(img(image.clone()).size_full().object_fit(ObjectFit::Cover))
                .into_any_element();
        }
        let icon = match item.section {
            "plugins" => IconName::Box,
            "connectors" => IconName::Plug,
            _ => IconName::Sparkles,
        };
        Icon::from(icon).size_6().text_color(c.muted_fg).into_any_element()
    }
}
impl Market {
    pub(super) fn grid(&self, items: &[&Item], cx: &Context<Self>) -> Div {
        let columns = self.layout.columns();
        let count = if self.loading() { self.size } else { items.len() };
        let c = Colors::get(cx);
        let mut grid = v_flex().flex_shrink_0().min_w_0().w_full().gap_3();
        for start in (0..count).step_by(columns) {
            let mut row = h_flex().items_stretch().min_w_0().w_full().flex_shrink_0().gap_3();
            for index in start..start + columns {
                row = if let Some(item) = items.get(index) {
                    row.child(self.card(item, index == 0, cx))
                } else if index < count {
                    row.child(div().flex_1().min_w_0().h(rems(11.)).bg(c.muted).rounded(px(10.)))
                } else {
                    row.child(div().flex_1().min_w_0())
                };
            }
            grid = grid.child(row);
        }
        if count == 0 && self.errors.is_empty() {
            grid = grid.child(
                h_flex().justify_center().text_sm().text_color(c.muted_fg).py_10().child("没有匹配的能力"),
            );
        }
        // 各来源分批并入并重排，首屏尚未稳定时不要记住临时卡片高度。
        if items.is_empty() || self.pending != 0 {
            return grid;
        }
        self.measure_cards(grid, cx)
    }
    fn measure_cards(&self, grid: Div, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let layout = self.layout;
        grid.on_children_prepainted(move |rows, w, cx| {
            let Some(view) = owner.upgrade() else { return };
            let s = view.read(cx);
            if s.loading() || rows.is_empty() || layout.width <= 0. {
                return;
            }
            let tallest = rows.iter().map(|r| f32::from(r.size.height)).fold(0., f32::max);
            if tallest > s.layout.card + 1. {
                let owner = owner.clone();
                w.defer(cx, move |_, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if s.pending != 0
                            || s.layout.width != layout.width
                            || s.layout.rem != layout.rem
                            || s.layout.mobile != layout.mobile
                        {
                            return;
                        }
                        s.layout.card = tallest;
                        cx.notify();
                    });
                });
            }
        })
    }
    fn card_category<'a>(&self, item: &'a Item) -> &'a str {
        match (self.section, item.remote) {
            ("connectors", true) => "远程服务",
            ("connectors", false) => "本机 / 当前服务端",
            _ if item.category.is_empty() => "未分类",
            _ => item::category_label(&item.category),
        }
    }
    fn card(&self, item: &Item, first: bool, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let summary = if item.summary.is_empty() { "暂未提供说明" } else { &item.summary };
        let category = self.card_category(item);
        v_flex()
            .id(SharedString::from(item.route()))
            .role(Role::Article)
            .aria_label(item.name.clone())
            .flex_1()
            .min_w_0()
            .min_h(px(176.))
            .gap_2()
            .rounded(px(10.))
            .border_1()
            .border_color(c.border)
            .bg(c.background)
            .p(rems(0.875))
            .hover(move |v| v.border_color(c.foreground.opacity(0.25)))
            .in_focus(move |v| v.shadow(vec![
                BoxShadow::new(px(0.), px(0.), c.background).spread_radius(px(2.)),
                BoxShadow::new(px(0.), px(0.), c.primary).spread_radius(px(4.)),
            ]))
            .child(self.card_header(item, first, cx))
            .child(
                div()
                    .min_h(rems(2.5))
                    .min_w_0()
                    .text_size(px(13.))
                    .line_height(rems(1.25))
                    .text_color(c.muted_fg)
                    .line_clamp(2)
                    .overflow_hidden()
                    .child(summary.to_owned()),
            )
            .child(
                h_flex()
                    .min_w_0()
                    .gap(rems(0.375))
                    .text_xs()
                    .line_height(rems(1.))
                    .text_color(c.muted_fg)
                    .child(div().min_w_0().truncate().child(category.to_owned()))
                    .child("·")
                    .child(div().min_w_0().truncate().child(item.source_name.clone())),
            )
            .when_some(item.status, |v, status| {
                v.child(div().text_xs().line_height(rems(1.)).text_color(c.muted_fg).child(status))
            })
            .child(self.card_footer(item, cx))
    }
    fn card_header(&self, item: &Item, first: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let selected = item.clone();
        let kind = match item.section {
            "plugins" => "插件",
            "connectors" => "连接器",
            _ => "技能",
        };
        let publisher = if self.section == "connectors" && item.publisher == item.source_name {
            if item.namespace.is_empty() {
                kind
            } else {
                &item.namespace
            }
        } else {
            &item.publisher
        };
        let publisher = SharedString::from(publisher.to_owned());
        let title = Button::new("market-card-title")
            .ghost()
            .p_0()
            .min_w_0()
            .max_w_full()
            .h_5()
            .justify_start()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .tooltip(item.name.clone())
            .accessibility_label(item.name.clone())
            .when(first, |b| b.track_focus(&self.first_title))
            .child(div().min_w_0().truncate().child(item.name.clone()))
            .on_click(cx.listener(move |s, _, w, cx| s.show_detail(&selected, w, cx)));
        h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(self.icons.icon(item, c))
            .child(
                v_flex().flex_1().min_w_0().items_start().gap_0p5().child(title).child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_xs()
                        .line_height(rems(1.))
                        .text_color(c.muted_fg)
                        .child(publisher.clone())
                        .id("market-card-publisher")
                        .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(publisher.clone()).build(w, cx)),
                ),
            )
            .child(div().flex_shrink_0().text_xs().text_color(c.muted_fg).child(kind))
    }
    fn card_footer(&self, item: &Item, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let selected = item.clone();
        let installed = self.is_installed(item);
        let version = item.installed.as_deref().unwrap_or(&item.version);
        let version = if version.is_empty() { "—" } else { version };
        let label = if installed { format!("已安装 · {version}") } else { format!("版本 {version}") };
        let action = if installed { "管理" } else { "查看详情" };
        h_flex()
            .w_full()
            .min_w_0()
            .mt_auto()
            .border_t_1()
            .border_color(c.border)
            .pt_2()
            .gap_2()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .when(installed, |v| v.child(Icon::from(IconName::Check).size(rems(0.875))))
                    .child(div().min_w_0().truncate().child(label)),
            )
            .child(
                h_flex().gap_1().flex_shrink_0().children(self.reference_button(item, cx)).child(
                    Button::new("market-card-detail")
                        .outline()
                        .small()
                        .rounded_md()
                        .px_2()
                        .h(px(if self.layout.mobile { 44. } else { 32. }))
                        .text_xs()
                        .tooltip(format!("{action} · {}", item.name))
                        .accessibility_label(format!("{action} · {}", item.name))
                        .child(action)
                        .child(Icon::from(IconName::ArrowRight).size(rems(0.875)))
                        .on_click(cx.listener(move |s, _, w, cx| s.show_detail(&selected, w, cx))),
                ),
            )
    }
}
