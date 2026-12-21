use super::*;

impl Resources {
    pub(super) fn card(&self,item:&Item,cx:&Context<Self>)->impl IntoElement {
        let a=&item.artifact;
        let id=a.id;let selected=self.selected.contains(&id);
        let name=a.display_name.clone();
        let c=Colors::get(cx);
        let hint=name.clone();
        let (kind,icon,color)=kind(item);
        let toggle=Checkbox::new(("select-resource",id as usize)).checked(selected)
            .accessibility_label(format!("选择 {name}")).on_click(cx.listener(move|s,value,_,cx|{
                if *value{s.selected.insert(id);}else{s.selected.remove(&id);}
                cx.stop_propagation();cx.notify();
            }));
        let body=if self.grid {
            v_flex().relative().w_full().min_w_0().h_full().rounded(px(10.)).border_1().border_color(c.border).overflow_hidden()
                .group_hover("resource-card",move|v|v.border_color(c.foreground.opacity(0.3)))
                .child(self.cover(item,(kind,icon,color),cx))
                .child(v_flex().w_full().min_w_0().p_4().gap_3()
                    .child(div().min_h(px(40.)).text_sm().line_height(px(20.)).line_clamp(2).font_weight(FontWeight::MEDIUM).child(name.clone()))
                    .child(source_label(a,cx))
                    .child(h_flex().pt_3().border_t_1().border_color(c.border.opacity(0.6)).justify_between()
                        .text_xs().text_color(c.muted_fg).child(crate::relative_time::local_date_text(&item.created_at,"%Y年%-m月%-d日").unwrap_or_default())
                        .children(status(a,cx))))
                .child(div().absolute().top_2().left_2().child(toggle))
        }else{
            v_flex().w_full().min_w_0().py_1().border_b_1().border_color(c.border.opacity(0.6))
                .child(source_label(a,cx))
                .child(h_flex().min_w_0().gap_3().p_2().child(toggle).child(Icon::from(icon).size_5().text_color(rgb(color)))
                    .child(v_flex().min_w_0().flex_1().child(div().truncate().text_sm().child(name.clone()))
                        .child(div().text_xs().truncate().text_color(c.muted_fg).child(a.path.clone()))).children(status(a,cx)))
        };
        let actions=cx.weak_entity();let target=item.clone();
        let click=item.clone();
        let button = gpui_kit::base::Button::new(("resource", id as usize)).accessibility_label(name);
        button
            .tooltip(move|w,cx|gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w,cx))
            .group("resource-card").focus_visible(move|v|v.shadow(vec![BoxShadow::new(px(0.),px(0.),c.primary).spread_radius(px(2.))]))
            .flex().items_stretch().justify_start().w_full().min_w_0().rounded(px(10.))
            .when(self.grid, |v| v.h_full()).when(!self.grid, |v| v.hover(move |s| s.bg(c.muted.opacity(0.5))))
            .child(body)
            .on_click(cx.listener(move|s,_,w,cx|s.preview(&click,w,cx)))
            .context_menu(move |menu,_,cx|Self::menu(menu,(actions.clone(),target.clone()),cx))
    }
    fn cover(&self,item:&Item,(kind,icon,color):(&'static str,IconName,u32),cx:&Context<Self>)->Div{
        let c=Colors::get(cx);
        let a=&item.artifact;
        let bg=match kind{"文档"=>0x0ea5e9,"代码"=>0x6366f1,"表格"=>0x10b981,"视频"|"音频"=>0xf43f5e,_=>0x64748b};
        let placeholder=h_flex().size(px(64.)).rounded(px(10.)).justify_center().bg(rgb(color)).child(Icon::from(icon).size(px(36.)).text_color(white()));
        let gif=crate::workspace_pages::artwork::format(&a.path).or_else(||crate::workspace_pages::artwork::format(&a.display_name))==Some("gif");
        let visual=if kind=="图片" && a.status=="available" && !gif {
            self.image_cover(a,cx)
        } else {placeholder.into_any_element()};
        h_flex().w_full().flex_shrink_0().h(px({
            let columns=((self.width+16.)/256.).floor().clamp(1.,24.);
            ((self.width-16.*(columns-1.))/columns)*9./16.
        })).relative().justify_center().overflow_hidden()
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
    if a.kind=="directory"{return ("文件夹",IconName::Folder,0xf59e0b);}
    let url=url::Url::parse(&a.path).ok();
    let path=url.as_ref().filter(|_|a.kind=="url").map(|u|u.path()).unwrap_or(&a.path);
    let ext=std::path::Path::new(path).extension().or_else(||std::path::Path::new(&a.display_name).extension()).and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str(){
        "png"|"jpg"|"jpeg"|"gif"|"webp"|"svg"|"bmp"|"avif"|"ico"=>("图片",IconName::FileImage,0x0ea5e9),
        _ if a.kind=="url"=>("链接",IconName::Link,0x3b82f6),
        "pdf"|"doc"|"docx"|"txt"|"md"|"ppt"|"pptx"|"epub"|"odt"|"rtf"|"rst"|"markdown"=>("文档",IconName::FileText,0x8b5cf6),
        "xls"|"xlsx"|"ods"|"csv"|"tsv"=>("表格",IconName::FileSpreadsheet,0x10b981),
        "zip"|"7z"|"rar"|"gz"|"xz"|"tar"|"bz2"|"zst"|"tgz"|"iso"|"cab"|"lz"|"lzma"=>("压缩包",IconName::FileArchive,0xf97316),
        "mp4"|"mov"|"avi"|"webm"|"mkv"|"3gp"|"m4v"|"ogv"=>("视频",IconName::Play,0xf43f5e),
        "mp3"|"wav"|"ogg"|"m4a"|"aac"|"flac"|"opus"|"oga"|"wma"=>("音频",IconName::Activity,0xd946ef),
        "db"|"sqlite"|"sqlite3"|"duckdb"|"pgsql"=>("数据库",IconName::Database,0x0284c7),
        "woff"|"woff2"|"ttf"|"otf"|"eot"=>("字体",IconName::File,0x14b8a6),
        "json"|"jsonl"|"json5"|"jsonc"|"toml"|"yaml"|"yml"|"xml"|"ini"|"cfg"|"env"|"conf"|"graphql"|"xsd"|"xsl"|"ndjson"|"plist"|"properties"|"hcl"|"tf"|"tfvars"|"proto"=>("数据",IconName::FileCode,0x06b6d4),
        "html"|"htm"|"js"|"jsx"|"css"|"py"|"go"|"rs"|"ts"|"tsx"|"cpp"|"c"|"h"|"java"|"cs"|"sh"|"ps1"|"rb"|"scala"|"vue"|"swift"|"kt"|"php"|"sql"=>("代码",IconName::FileCode,0x6366f1),
        _=>("文件",IconName::File,0x64748b)
    }
}

impl Resources {
    fn image_cover(&self, a: &crate::search::Artifact, cx: &Context<Self>) -> AnyElement {
        #[cfg(windows)]
        if let Some(small) = self.small_cover(a,cx) {
            return small;
        }
        #[cfg(not(windows))]
        let _ = cx;
        let image = if a.kind == "url" {img(SharedString::from(a.path.clone()))} else {img(PathBuf::from(&a.path))};
        image.image_cache(&self.image_cache).absolute().inset_0().size_full().object_fit(ObjectFit::Contain)
            .with_fallback(||div().flex().size_full().justify_center().items_center().text_xs()
                .child("图片加载失败").into_any_element()).into_any_element()
    }
}
