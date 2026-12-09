use super::*;

fn source_label(value: &str) -> &str {
    match value { "" => "全部来源", "official" => "官方", "organization" => "组织", "user" => "社区", other => other }
}

impl Render for Market {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::get(cx);
        let query = self.query.read(cx).value().trim().to_lowercase();
        let rows: Vec<_> = self.items.iter().filter(|i| (self.section == "all" || self.section == i.section)
            && (self.source.is_empty() || self.source == i.source) && i.search.contains(&query)).collect();
        let pages = rows.len().div_ceil(self.size).max(1);
        self.page = self.page.clamp(1,pages);
        let visible = rows.iter().skip((self.page-1)*self.size).take(self.size).copied().collect::<Vec<_>>();
        let columns = if w.viewport_size().width >= px(1150.) { 3 } else if w.viewport_size().width >= px(800.) { 2 } else { 1 };
        let mut list = v_flex().gap_3();
        for chunk in visible.chunks(columns) {
            let mut row = h_flex().items_stretch().gap_3();
            for item in chunk { row = row.child(self.card(item, cx)); }
            for _ in chunk.len()..columns { row = row.child(div().flex_1().min_w_0()); }
            list = list.child(row);
        }
        let sources: std::collections::BTreeSet<_> = self.items.iter().filter(|i| self.section=="all" || i.section==self.section)
            .map(|i| i.source.as_str()).filter(|s| !s.is_empty()).collect();
        v_flex().size_full().p_2().bg(colors.sidebar).child(
            v_flex().id("market-scroll").size_full().min_h_0().overflow_y_scroll().rounded_xl().border_1().border_color(colors.border)
                .bg(colors.background).px(px(30.)).py(px(26.)).gap_4()
                .child(self.heading(cx)).child(self.sections(cx))
                .child(h_flex().gap_2().child(Input::new(&self.query).aria_label("搜索能力").cleanable(true))
                    .child(Button::new("refresh-market").ghost().icon(IconName::RefreshCw)
                        .accessibility_label("刷新").on_click(cx.listener(|s,_,_,cx| s.reload(cx))))
                    .child(div().id("market-quick-pages").child(self.pagination(pages,cx))))
                .child(h_flex().flex_wrap().gap_1().children(std::iter::once("").chain(sources).map(|source| {
                    let key=source.to_owned();
                    Button::new(SharedString::from(format!("market-source-{source}"))).ghost().small()
                        .label(source_label(source).to_owned()).when(self.source==source, |b| b.bg(colors.muted))
                        .on_click(cx.listener(move |s,_,_,cx| {s.source=key.clone();s.page=1;cx.notify();}))
                })))
                .children(self.errors.iter().map(|e| div().text_sm().text_color(colors.danger()).child(e.clone())))
                .when(rows.is_empty(), |v| v.child(div().p_5().text_sm().text_color(colors.muted_fg)
                    .child(if self.pending>0 {"正在加载能力…"} else {"没有匹配的能力"})))
                .child(list)
                .child(h_flex().flex_wrap().justify_between().gap_2().pt_3().border_t_1().border_color(colors.border)
                    .child(format!("共 {} 项",rows.len())).child(self.sizes(cx)).child(div().id("market-footer-pages").child(self.pagination(pages,cx)))))
    }
}

impl Market {
    fn heading(&self,cx:&Context<Self>)->Div {
        let c=Colors::get(cx);
        h_flex().flex_wrap().gap_2().child(v_flex().flex_1().min_w_0().gap_1()
            .child(div().text_2xl().font_weight(FontWeight::SEMIBOLD).child("能力市场"))
            .child(div().text_sm().text_color(c.muted_fg).child("为当前任务添加技能、连接器和插件。")))
            .children([("我的上传","mine"),("创建上传","upload")].map(|(label, action)| self.action(label,action,cx)))
    }
    fn action(&self, label:&'static str, action:&'static str, cx:&Context<Self>) -> Button {
        Button::new(label).outline().label(label).on_click(cx.listener(move|s,_,w,cx|{
            s.navigate(&format!("section={}&action={action}",s.section),w,cx);
        }))
    }
    fn sections(&self,cx:&Context<Self>)->Div {
        let c=Colors::get(cx);
        h_flex().gap_2().flex_wrap().border_b_1().border_color(c.border)
            .children(SECTIONS.map(|(key,label)| Button::new(label).ghost().label(label)
                .when(self.section==key,|b|b.border_b_2().border_color(c.foreground))
                .on_click(cx.listener(move|s,_,_,cx|{s.section=key;s.source.clear();s.page=1;cx.notify();}))))
            .child(div().flex_1()).child(self.action("已安装","installed",cx))
    }
    fn card(&self, item:&Item,cx:&Context<Self>)->impl IntoElement {
        let c=Colors::get(cx);
        let route=item.route();
        let title=item.name.clone();
        v_flex().id(SharedString::from(route.clone())).role(Role::Button).aria_label(title.clone())
            .flex_1().min_w_0().min_h(px(150.)).rounded_lg().border_1().border_color(c.border).p_4().gap_2()
            .cursor_pointer().hover(move|v|v.bg(c.muted.opacity(0.35)))
            .child(h_flex().gap_2().child(Icon::from(match item.section{"plugins"=>IconName::Package,"connectors"=>IconName::Plug,_=>IconName::BookOpen}).size_5())
                .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(title)))
            .child(div().text_xs().text_color(c.muted_fg).child(source_label(&item.source).to_owned()))
            .child(div().text_sm().line_clamp(2).child(item.summary.clone()))
            .child(div().text_xs().text_color(c.muted_fg).child(item.version.clone()))
            .on_click(cx.listener(move|s,_,w,cx|s.navigate(&route,w,cx)))
    }
    fn sizes(&self,cx:&Context<Self>)->Div {
        h_flex().gap_1().children(PAGE_SIZES.map(|size| Button::new(("market-size",size)).ghost().small()
            .label(format!("{size} 项/页")).disabled(self.size==size)
            .on_click(cx.listener(move|s,_,_,cx|{s.size=size;s.page=1;cx.notify();}))))
    }
    fn pagination(&self,pages:usize,cx:&Context<Self>)->Div {
        let shown:std::collections::BTreeSet<_>=[1,self.page.saturating_sub(1),self.page,self.page+1,pages]
            .into_iter().filter(|n|*n>0 && *n<=pages).collect();
        let mut nav=h_flex().gap_1(); let mut last=0;
        for page in shown {
            if page>last+1 {nav=nav.child("…");}
            nav=nav.child(Button::new(("market-page",page)).ghost().small().label(page.to_string())
                .accessibility_label(format!("第 {page} 页")).when(page==self.page,|b|b.bg(Colors::get(cx).muted))
                .on_click(cx.listener(move|s,_,_,cx|{s.page=page;cx.notify();})));
            last=page;
        }
        nav
    }
}
