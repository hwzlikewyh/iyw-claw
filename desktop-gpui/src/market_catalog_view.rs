use super::*;

const SMALL_SCREEN: f32 = 640.;
impl Render for Market {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mobile = w.viewport_size().width < px(SMALL_SCREEN);
        let rem = f32::from(w.rem_size());
        if self.layout.mobile != mobile || self.layout.rem != rem {
            self.layout.card = 0.;
            self.layout.mobile = mobile;
            self.layout.rem = rem;
        }
        if self.local_inventory() {
            let body = v_flex().size_full().min_w_0().min_h_0()
                .child(self.heading(cx)).child(self.sections(cx)).child(self.toolbar(0, cx))
                .children(self.reference_notice(cx)).children(self.task_list(cx)).child(self.inventory_content(cx));
            return self.catalog_panel(body, cx);
        }
        let (total, range) = self.visible_page(cx);
        let visible: Vec<_> = self.filtered.as_deref().unwrap_or_default()[range]
            .iter().map(|&i| &self.items[i]).collect();
        self.icons.sync(&visible, (&self.api, self.generation), cx);
        let owner = cx.weak_entity();
        let layout = self.layout;
        let scroll = self.scroll.clone();
        let body = v_flex()
            .min_w_0()
            .w_full()
            .flex_shrink_0()
            .child(self.heading(cx))
            .child(self.sections(cx))
            .child(self.toolbar(total, cx))
            .children(self.reference_notice(cx))
            .children(self.feedback(cx))
            .children(self.task_list(cx))
            .child(self.grid(&visible, cx))
            .child(self.footer(total, cx))
            .on_children_prepainted(move |children, w, cx| {
                layout.measure((&scroll, children), w, (owner.clone(), cx));
            });
        self.catalog_panel(body, cx)
    }
}
impl Market {
    fn catalog_panel(&self, body: Div, cx: &App) -> Div {
        let mobile = self.layout.mobile;
        let c = Colors::get(cx);
        let panel = div()
            .id("market-scroll")
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .bg(c.background)
            .text_color(c.foreground)
            .border_color(c.border)
            .pb_5()
            .when(mobile, |v| v.border_y_1().px(px(18.)).pt(px(22.)))
            .when(!mobile, |v| v.rounded(px(18.)).border_1().px(px(30.)).pt(px(26.)))
            .child(body);
        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .when(!mobile, |v| v.p_2())
            .bg(rgb(if c.dark { 0x171717 } else { 0xf3f5f6 }))
            .child(panel)
    }
    fn visible_page(&mut self, cx: &mut Context<Self>) -> (usize, std::ops::Range<usize>) {
        let rows=self.filtered.get_or_insert_with(||{
            let query=self.query.read(cx).value().trim().to_lowercase();
            self.items.iter().enumerate().filter_map(|(index,item)| {
                ((self.section=="all" || self.section==item.section)
                    && match self.source.as_str() {
                        "installed" => item.installed.is_some(),
                        "needs_update" => item.status == Some("有可用更新"),
                        source => source.is_empty() || source == item.source,
                    }
                    && (self.category.is_empty() || self.category==item.category)
                    && item.search.contains(&query)).then_some(index)
            }).collect()
        });
        if self.automatic && !rows.is_empty() && self.layout.card > 0. && self.layout.capacity() != self.size {
            self.size = self.layout.capacity();
            self.page = 1;
            self.scroll.set_offset(Point::default());
        }
        let total = rows.len();
        self.page = self.page.clamp(1, total.div_ceil(self.size).max(1));
        let start = (self.page - 1) * self.size;
        (total, start..(start + self.size).min(total))
    }
    fn heading(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mobile = self.layout.mobile;
        let actions = self.heading_buttons(cx);
        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .justify_between()
            .mb(px(18.))
            .gap(px(if mobile { 16. } else { 24. }))
            .child(
                v_flex()
                    .min_w_0()
                    .gap(px(7.))
                    .child(
                        div()
                            .text_size(px(if mobile { 22. } else { 24. }))
                            .line_height(relative(1.4))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("能力市场"),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(relative(1.5))
                            .text_color(c.muted_fg)
                            .child("为当前任务添加技能、连接器和插件。"),
                    ),
            )
            .child(actions)
    }
    fn heading_buttons(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mobile = self.layout.mobile;
        let height = px(if mobile { 44. } else { 36. });
        h_flex()
            .gap_2().min_w_0().max_w_full().flex_wrap()
            .when(mobile, |v| v.w_full())
            .child(
                Button::new("market-mine")
                    .outline()
                    .h(height)
                    .px_3()
                    .rounded_md()
                    .label("我的上传")
                    .on_click(cx.listener(|s, _, w, cx| s.market_action("mine", w, cx))),
            )
            .child(
                Button::new("market-upload")
                    .custom(gpui_kit::component::button::ButtonCustomVariant::new(cx)
                        .foreground(c.background)
                        .hover(c.foreground.opacity(0.9))
                        .active(c.foreground.opacity(0.8)))
                    .h(height)
                    .px_3()
                    .rounded_md()
                    .bg(c.foreground)
                    .text_color(c.background)
                    .icon(IconName::Plus)
                    .label("创建 / 上传")
                    .on_click(cx.listener(|s, _, w, cx| s.market_action("upload", w, cx))),
            )
    }
    fn section_tabs(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut tabs = h_flex()
            .id("capability-types")
            .role(Role::TabList)
            .aria_label("能力类型")
            .min_w_0()
            .gap_6()
            .overflow_x_scroll();
        for (key, label) in SECTIONS {
            let active = self.section == key;
            tabs = tabs.child(
                gpui_kit::base::Button::new(key)
                    .accessibility_label(label)
                    .role(Role::Tab)
                    .aria_selected(active)
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .min_h(px(44.))
                    .pt(px(10.))
                    .pb(px(13.))
                    .border_b_2()
                    .border_color(transparent_black())
                    .text_sm()
                    .line_height(rems(1.25))
                    .text_color(c.muted_fg)
                    .child(label)
                    .when(active, |b| {
                        b.border_color(c.foreground).font_weight(FontWeight::MEDIUM).text_color(c.foreground)
                    })
                    .hover(move |v| v.text_color(c.foreground))
                    .on_click(cx.listener(move |s, _, w, cx| s.change_section(key, w, cx))),
            );
        }
        tabs
    }
    fn sections(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .w_full()
            .min_w_0()
            .gap_5()
            .justify_between()
            .border_b_1()
            .border_color(c.border)
            .child(self.section_tabs(cx))
            .child(
                Button::new("market-installed")
                    .ghost()
                    .flex_shrink_0()
                    .h_11()
                    .px_0()
                    .gap_1()
                    .text_size(px(13.))
                    .text_color(c.muted_fg)
                    .accessibility_label("已安装")
                    .child("已安装")
                    .child(Icon::from(IconName::ChevronRight).size_4())
                    .on_click(cx.listener(|s, _, w, cx| s.market_action("installed", w, cx))),
            )
    }
    fn feedback(&self, cx: &Context<Self>) -> Option<Div> {
        if self.errors.is_empty() {
            return None;
        }
        Some(
            v_flex()
                .gap_2()
                .py_8()
                .items_start()
                .child(
                    div()
                        .id("market-error")
                        .role(Role::Alert)
                        .text_sm()
                        .text_color(Colors::get(cx).danger())
                        .child(self.errors.join(" · ")),
                )
                .child(
                    Button::new("retry-market")
                        .outline()
                        .label("重试")
                        .on_click(cx.listener(|s, _, _, cx| s.reload(cx))),
                ),
        )
    }
}
