use super::*;

impl Resources {
    pub(super) fn card(&self,item:&Item,w:&mut Window,cx:&mut Context<Self>)->impl IntoElement {
        let a=&item.artifact;
        if !self.grid { return self.list_card(item,w,cx).into_any_element(); }
        let id=a.id;
        let name=a.display_name.clone();
        let c=Colors::get(cx);
        let hint=name.clone();
        let (kind,icon,color)=kind(item);
        let toggle=self.select_file(id, &name, cx);
        let body={
            v_flex().relative().w_full().min_w_0().h_full().rounded(px(10.)).border_1().border_color(c.border).overflow_hidden()
                .group_hover("resource-card",move|v|v.border_color(c.foreground.opacity(0.3)))
                .child(self.cover((item,kind,icon,color),w,cx))
                .child(v_flex().w_full().min_w_0().p_4().gap_3()
                    .child(div().min_h(px(40.)).text_sm().line_height(px(20.)).line_clamp(2).font_weight(FontWeight::MEDIUM).child(name.clone()))
                    .child(source_label(a,cx))
                    .child(h_flex().pt_3().border_t_1().border_color(c.border.opacity(0.6)).justify_between()
                        .text_xs().text_color(c.muted_fg).child(crate::relative_time::local_date_text(&item.created_at,"%Y年%-m月%-d日").unwrap_or_default())
                        .children(status(a,cx))))
                .child(div().absolute().top_2().left_2().child(toggle))
        };
        let actions=cx.weak_entity();let target=item.clone();
        let click=item.clone();
        let button = gpui_kit::base::Button::new(("resource", id as usize)).accessibility_label(name);
        button
            .tooltip(move|w,cx|gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w,cx))
            .group("resource-card").focus_visible(move|v|v.shadow(vec![BoxShadow::new(px(0.),px(0.),c.primary).spread_radius(px(2.))]))
            .flex().items_stretch().justify_start().w_full().min_w_0().rounded(px(10.))
            .h_full()
            .child(body)
            .on_click(cx.listener(move|s,_,w,cx|s.preview(&click,w,cx)))
            .context_menu(move |menu,_,cx|Self::menu(menu,(actions.clone(),target.clone()),cx))
            .into_any_element()
    }

    pub(super) fn select_file(&self, id:i64, name:&str, cx:&Context<Self>) -> Checkbox {
        Checkbox::new(("select-resource",id as usize)).checked(self.selected.contains(&id))
            .accessibility_label(format!("选择 {name}")).on_click(cx.listener(move|s,value,_,cx|{
                if *value{s.selected.insert(id);}else{s.selected.remove(&id);}
                cx.stop_propagation();cx.notify();
            }))
    }

    fn list_card(&self, item:&Item, w:&mut Window, cx:&mut Context<Self>) -> Div {
        let c = Colors::get(cx);
        let a = &item.artifact;
        let source = a.conversation_title.clone().filter(|s|!s.is_empty()).unwrap_or_else(||"未命名会话".into());
        v_flex().w_full().min_w_0().py_1().border_b_1().border_color(c.border.opacity(0.6))
            .child(h_flex().min_w_0().gap_1p5().px_2().pt_1().text_xs().text_color(c.muted_fg)
                .child(Icon::from(IconName::MessageSquare).size_3().flex_shrink_0())
                .child(div().text_size(px(10.)).flex_shrink_0().child("来自会话"))
                .child(div().truncate().child(source)))
            .child(self.panel_row(item,Some(w),cx))
    }
    fn cover(&self,(item,kind,icon,color):(&Item,&'static str,IconName,u32),w:&mut Window,cx:&mut Context<Self>)->Div{
        let c=Colors::get(cx);
        let a=&item.artifact;
        let bg=match kind{"文档"=>0x0ea5e9,"代码"=>0x6366f1,"表格"=>0x10b981,"视频"|"音频"=>0xf43f5e,_=>0x64748b};
        let placeholder=h_flex().size(px(64.)).rounded(px(10.)).justify_center().bg(rgb(color)).child(Icon::from(icon).size(px(36.)).text_color(white()));
        let gif=crate::workspace_pages::artwork::format(&a.path).or_else(||crate::workspace_pages::artwork::format(&a.display_name))==Some("gif");
        let visual=if kind=="图片" && a.status=="available" && a.kind=="url" {
            let key=format!("resource-photo:{}:{}",a.id,item.last_checked_at).into();
            crate::artifact_thumbnail::cover((key,&a.path,self.api.clone()),(w,cx),self.cover_height())
        }else if kind=="图片" && a.status=="available" && !gif {
            self.image_cover(a,cx)
        } else {placeholder.into_any_element()};
        h_flex().w_full().flex_shrink_0().h(self.cover_height()).relative().justify_center().overflow_hidden()
            .border_b_1().border_color(c.border).bg(c.background.blend(Hsla::from(rgb(bg)).opacity(if c.dark{0.13}else{0.045})))
            .child(visual)
            .child(h_flex().absolute().right_3().top_3().size_7().justify_center()
                .rounded_md().border_1().border_color(c.border).bg(c.background.opacity(0.95))
                .opacity(0.).group_hover("resource-card",|v|v.opacity(1.)).in_focus(|v| v.opacity(1.))
                .child(Icon::from(IconName::ArrowUpRight).size(px(14.))))
            .child(div().absolute().left_3().bottom_3().px_1p5().py_0p5().rounded_sm().border_1().border_color(c.border.opacity(0.6))
                .bg(c.background.opacity(0.95)).text_size(px(10.)).text_color(c.muted_fg).child(kind))
    }
}
fn status(item:&crate::search::Artifact,cx:&App)->Option<Div>{
    (item.status!="available").then(||div().text_xs().text_color(Colors::get(cx).danger()).child(if item.status=="missing"{"文件已不存在"}else{"无法访问"}))
}
fn source_label(item:&crate::search::Artifact,cx:&App)->Div{
    let c=Colors::get(cx);
    let hint=item.conversation_title.clone().filter(|s|!s.is_empty()).unwrap_or_else(||"未命名会话".into());
    h_flex().min_w_0().gap_1p5().px_2().py_1p5().rounded_md().border_1()
        .border_color(Hsla::from(rgb(0x10b981)).opacity(0.2)).bg(Hsla::from(rgb(0x10b981)).opacity(0.05))
        .text_xs().text_color(rgb(if c.dark{0x6ee7b7}else{0x065f46})).child(Icon::from(IconName::MessageSquare).size_3())
        .child(div().flex_shrink_0().text_size(px(10.)).child("来自会话"))
        .child(div().id(("resource-source",item.id as usize)).truncate().child(hint.clone())
            .tooltip(move|w,cx|gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w,cx)))
}
pub(super) fn kind(item:&Item)->(&'static str,IconName,u32){
    let a=&item.artifact;
    crate::artifact_kind::visual(&a.kind,&a.path,&a.display_name)
}

impl Resources {
    fn cover_height(&self) -> Pixels {
        let columns=((self.width+16.)/256.).floor().clamp(1.,24.);
        px((((self.width-16.*(columns-1.))/columns)*9./16.).max(1.))
    }

    fn image_cover(&self, a: &crate::search::Artifact, cx: &Context<Self>) -> AnyElement {
        #[cfg(windows)]
        if let Some(small) = self.small_cover(a,cx) {
            return small;
        }
        #[cfg(not(windows))]
        let _ = cx;
        let image = img(PathBuf::from(&a.path));
        image.image_cache(&self.image_cache).absolute().inset_0().size_full().object_fit(ObjectFit::Contain)
            .with_fallback(||div().flex().size_full().justify_center().items_center().text_xs()
                .child("图片加载失败").into_any_element()).into_any_element()
    }
}
