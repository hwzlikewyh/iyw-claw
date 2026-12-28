use super::*;

impl Render for Resources {
    fn render(&mut self,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement{
        if let Some(side)=&self.sidebar{return self.sidebar_view(side,cx);}
        let c=Colors::get(cx);
        let side:f32=if w.viewport_size().width>=px(1024.){32.}else if w.viewport_size().width>=px(640.){24.}else{16.};
        let owner=cx.weak_entity();
        v_flex().size_full().min_w_0()
            .child(h_flex().min_h(px(56.)).flex_shrink_0().px(px(side.min(24.))).gap_3().border_b_1().border_color(c.border)
                .child(h_flex().justify_center().size_8().rounded_md().bg(c.foreground)
                    .child(Icon::from(IconName::LibraryBig).size_4().text_color(c.background)))
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("资源区")))
            .child(v_flex().px(px(side)).flex_1().min_h_0().min_w_0()
                .child(self.heading(cx)).child(self.toolbar(w,cx))
                .children(self.operations.read(cx).feedback(cx))
                .children(self.selection_bar(cx)).child(self.results(w,cx))
                .children((!self.loading && self.error.is_none() && self.items.total>0).then(||self.pagination(cx)))
                .on_children_prepainted(move|bounds,w,cx|{
                    let Some(measured)=bounds.first().map(|b|f32::from(b.size.width)) else{return;};
                    let owner=owner.clone();
                    if owner.upgrade().is_some_and(|v|(v.read(cx).width-measured).abs()>1.) {
                        w.defer(cx,move|_,cx|{let _=owner.update(cx,|v,cx|{v.width=measured;cx.notify();});});
                    }
                }))
    }
}
impl Resources {
    fn heading(&self,cx:&Context<Self>)->Div{
        let c=Colors::get(cx);
        let stat=|n:usize,title|v_flex().gap_0p5().text_xs().text_color(c.muted_fg)
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(c.foreground).child(n.to_string())).child(title);
        let sessions=if self.session==0 {self.session_count}else{usize::from(self.items.total>0)};
        let today=local_today();
        let count=self.items.items.iter().filter(|i|crate::relative_time::local_date_text(&i.created_at,"%Y-%m-%d").as_deref()==Some(&today)).count();
        let filtered=self.session!=0 || !self.query.read(cx).value().trim().is_empty();
        v_flex().pt_7().pb_5().gap_4().child(h_flex().flex_wrap().items_start().gap_5()
            .child(v_flex().min_w_0().flex_1().gap_1().child(h_flex().gap_3()
                .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child("交付成果"))
                .when(!self.loading,|v|v.child(div().text_xs().px_2().py_0p5().rounded_md().bg(c.muted).text_color(c.muted_fg).child(format!("{} 项",self.items.total)))))
                .child(div().text_xs().text_color(c.muted_fg).child("把每次工作的结果沉淀下来，随时找到并继续使用")))
            .child(h_flex().flex_shrink_0().items_start().gap_5()
                .child(stat(sessions,"个会话")).child(stat(count,"项本页今日交付"))))
            .child(h_flex().gap_1p5().text_xs().text_color(c.muted_fg).child(Icon::from(IconName::PackageCheck).size(px(14.))).child(if filtered{"筛选结果"}else{"全部会话"}))
    }
    fn toolbar(&self,w:&Window,cx:&Context<Self>)->Div{
        let c=Colors::get(cx);
        let wide=self.width>=640.;
        let menu_width = (w.rem_size() * 22.).min(w.viewport_size().width - px(32.));
        let menu_height = (w.rem_size() * 18.).min(w.viewport_size().height * 0.4);
        let choose = Select::new(&self.sessions)
            .search_placeholder("搜索会话名称")
            .accessibility_label("按会话筛选")
            .icon(crate::sidebar_controls::icon(include_bytes!("../assets/sidebar/ChevronsUpDown.svg"), 16.))
            .highlight_matches(true)
            .menu_width(menu_width).menu_max_h(menu_height)
            .empty(move |_, _| div().p_3().text_sm().text_color(c.muted_fg).child("没有匹配的会话"))
            .h_9().rounded_md().min_w_0().bg(c.muted.opacity(0.25))
            .when(wide, |v| v.w(px(224.))).when(!wide, |v| v.w_full());
        let search=Input::new(&self.query).prefix(Icon::from(IconName::Search).size_4().text_color(c.muted_fg))
            .aria_label("搜索文件名、路径或会话").h_9().rounded_md().bg(c.muted.opacity(0.25)).cleanable(true);
        let switches=h_flex().id("resource-views").role(Role::Group).aria_label("视图模式")
            .flex_shrink_0().p(px(2.)).gap(px(2.)).rounded_md().bg(c.muted)
            .children([(true,"卡片视图",IconName::LayoutGrid),(false,"列表视图",IconName::List)].map(|(grid,title,icon)|
                Button::new(title).ghost().size_8().p_0().rounded_sm().accessibility_label(title).tooltip(title).icon(icon)
                    .toggled(self.grid == grid).text_color(c.muted_fg)
                    .when(self.grid==grid,|b|b.bg(c.background).text_color(c.foreground).shadow_sm())
                    .on_click(cx.listener(move|s,_,_,cx|{s.grid=grid;cx.notify();}))));
        let refresh=Button::new("refresh-resources").ghost().size_8().icon(IconName::RefreshCw)
            .accessibility_label("刷新").tooltip("刷新").loading(self.loading || self.refreshing)
            .disabled(self.loading||self.refreshing).on_click(cx.listener(|s,_,_,cx|s.load(true,cx)));
        let controls=h_flex().flex_shrink_0().gap_3().when(!wide,|v|v.w_full())
            .child(div().when(!wide,|v|v.flex_1().min_w_0()).child(choose)).child(switches).child(refresh);
        div().w_full().flex().flex_shrink_0().when(!wide,|v|v.flex_col()).items_center().gap_3().pb_4().border_b_1().border_color(c.border)
            .child(div().min_w_0().flex_shrink_0().w(px(if wide{(self.width-368.).max(150.)}else{self.width.max(1.)})).child(search))
            .child(controls)
    }
    fn selection_bar(&self,cx:&Context<Self>)->Option<Div>{
        if self.selected.is_empty(){return None;}
        let c=Colors::get(cx);
        Some(h_flex().justify_between().border_b_1().border_color(c.border).py_2().text_sm()
            .child(format!("已选择 {} 项",self.selected.len()))
            .child(Button::new("delete-selected-resources").ghost().text_color(c.danger()).label("删除选中").disabled(self.delete_busy)
                .on_click(cx.listener(|s,_,w,cx|{let items=s.items.items.iter().filter(|i|s.selected.contains(&i.artifact.id)).cloned().collect();s.delete(items,w,cx);}))))
    }
    fn results(&self,w:&mut Window,cx:&mut Context<Self>)->AnyElement{
        let c=Colors::get(cx);
        if self.loading || self.error.is_some() || self.items.items.is_empty(){
            let filtered=self.session>0 || !self.query.read(cx).value().trim().is_empty();
            let hint=if self.loading{"正在加载成果…"}else if self.error.is_some(){"加载成果失败"}else if filtered{"没有匹配的成果"}else{"暂无交付成果"};
            return v_flex().min_h_0().flex_1().justify_center().items_center().gap_3().text_sm().text_color(c.muted_fg)
                .child(Icon::from(IconName::PackageOpen).size_8()).child(hint)
                .when(self.error.is_some(),|v|v.child(Button::new("retry-resources").outline().label("重试").on_click(cx.listener(|s,_,_,cx|s.load(false,cx)))))
                .when(filtered && !self.loading && self.error.is_none(),|v|v.child(Button::new("clear-resource-search").ghost().label("清除搜索").on_click(cx.listener(|s,_,w,cx|{
                    s.query.update(cx,|i,cx|i.set_value("",w,cx));s.sessions.update(cx,|v,cx|v.set_selected_value(&0,w,cx));s.debounce=None;s.session=0;s.page=1;s.load(false,cx);
                })))).into_any_element();
        }
        let columns=(((self.width+16.)/256.).floor() as u16).clamp(1,24);
        let rows=self.items.items.iter().map(|i|self.card(i,w,cx)).collect::<Vec<_>>();
        div().id(("resource-results",self.page)).flex_1().min_h_0().overflow_y_scroll()
            .child(div().py_5().when(self.grid,|v|v.grid().grid_cols(columns).gap_4()).when(!self.grid,|v|v.flex().flex_col()).children(rows)).into_any_element()
    }
    fn pagination(&self, cx: &Context<Self>) -> impl IntoElement {
        let c=Colors::get(cx);let pages=self.items.total.div_ceil(PAGE_SIZE).max(1);
        let control=|prev:bool|{let (name,icon)=if prev{("上一页",IconName::ChevronLeft)}else{("下一页",IconName::ChevronRight)};
            Button::new(name).ghost().size_8().icon(icon).accessibility_label(name).tooltip(name).disabled(self.refreshing || if prev{self.page<=1}else{self.page>=pages})
            .on_click(cx.listener(move|s,_,_,cx|{s.page=if prev{s.page.saturating_sub(1).max(1)}else{(s.page+1).min(pages)};s.load(false,cx);}))};
        h_flex().id("resource-pages").role(Role::Navigation).aria_label("资源分页")
            .justify_between().flex_wrap().gap_2().flex_shrink_0().border_t_1().border_color(c.border).py_3().text_xs().text_color(c.muted_fg)
            .child(format!("显示第 {}–{} 项，共 {} 项",(self.page-1)*PAGE_SIZE+1,(self.page*PAGE_SIZE).min(self.items.total),self.items.total))
            .child(h_flex().gap_2().flex_shrink_0().child(control(true))
                .child(div().min_w_16().text_center().child(format!("第 {} / {pages} 页",self.page))).child(control(false)))
    }
}
fn local_today()->String{
    fn local<T:TryFrom<std::time::SystemTime>>(_:T)->Option<T>{T::try_from(std::time::SystemTime::now()).ok()}
    let gpui_kit::base::Date::Single(Some(day))=gpui_kit::base::Date::Single(Some("1970-01-01".parse().unwrap()))else{unreachable!()};
    day.to_datetime("00:00:00".parse().unwrap()).in_tz("UTC").ok().and_then(local).map(|z|z.date().to_string()).unwrap_or_default()
}
