use super::*;
use super::view::{fact,size};
use gpui_kit::component::ActiveTheme;
const TABS: [&str;6]=["概览","版本","文件","依赖","组件","安装目标"];
const TARGETS:usize=5;
impl Detail {
    pub(super) fn inspector_tabs(&self,cx:&Context<Self>)->Div{
        let c=Colors::get(cx);
        let data=self.data.as_ref().unwrap_or(&Value::Null);
        let version=&data["currentVersion"];
        let counts=[None,Some(self.versions.len()),version["fileCount"].as_u64().map(|n|n as usize),
            version["dependencies"].as_array().map(Vec::len),version["plugin"]["components"].as_array().map(Vec::len),
            data["installTargets"].as_array().map(Vec::len)];
        let mut bar=h_flex().id("detail-sections").role(Role::TabList).aria_label("详细信息")
            .min_w_0().h_11().flex_shrink_0().overflow_x_scroll().gap_1().px_3()
            .bg(c.muted.opacity(0.1)).border_b_1().border_color(c.border);
        for (i,label) in TABS.into_iter().enumerate(){
            if i==4 && self.item.section!="plugins" {continue}
            let active=i==self.tab;
            bar=bar.child(gpui_kit::base::Button::new(("detail-section",i))
                .role(Role::Tab).accessibility_label(label).aria_selected(active)
                .relative().flex().items_center().flex_shrink_0().h_9().px_3().gap_3()
                .text_xs().font_weight(FontWeight::MEDIUM).rounded(px(8.))
                .text_color(if active{c.foreground}else{c.muted_fg})
                .hover(move|v|v.text_color(c.foreground)).focus_visible(move|v|v.bg(c.muted))
                .child(label).when_some(counts[i],|v,n|v.child(div().rounded_full().px_1p5()
                    .bg(c.background).text_size(px(9.)).text_color(c.muted_fg).child(n.to_string())))
                .when(active,|v|v.child(div().absolute().left_0().right_0().bottom(px(-4.)).h(px(2.)).bg(c.foreground)))
                .on_click(cx.listener(move|s,_,_,cx|{
                    s.tab=i;
                    if i==TARGETS && s.agents.is_none(){s.read_agents(cx)}
                    cx.notify();
                })));
        }
        div().flex_shrink_0().w_full().min_w_0().child(bar)
    }
    pub(super) fn versions_view(&self,current:&Value,cx:&Context<Self>)->Div{
        let c=Colors::get(cx);
        let mut body=v_flex().gap_2().min_w_0();
        if self.version_error{
            body=body.child(Button::new("retry-versions").outline().rounded_full().label("版本加载失败，重试")
                .on_click(cx.listener(|s,_,_,cx|s.retry(cx))));
        }
        let missing=!self.versions.iter().any(|v|v["version"]==current["version"]);
        for (i,row) in std::iter::once(current).filter(|_|missing).chain(self.versions.iter()).enumerate(){
            let Some(version)=row["version"].as_str() else {continue};
            let selected=current["version"]==version;
            let status=match row["status"].as_str(){Some("failed")=>"构建失败",Some("artifact_pending")=>"准备中",_=>"可用"};
            let bytes=size(row.get("artifactSize").filter(|v|v.is_number()).unwrap_or(&row["packageSize"]));
            let version=version.to_owned();
            body=body.child(gpui_kit::base::Button::new(("select-version",i))
                .accessibility_label(format!("选择版本 {version}")).selected(selected)
                .disabled(status!="可用" || self.loading).w_full().h_10().px_3().flex().items_center().gap_2()
                .border_1().border_color(c.border).text_xs().rounded(px(8.))
                .hover(move|v|v.bg(c.muted)).focus_visible(move|v|v.border_color(c.primary))
                .when(selected,|v|v.border_color(c.primary.opacity(0.4)).bg(c.primary.opacity(0.05)))
                .child(div().flex_1().truncate().font_family(cx.theme().mono_font_family.clone()).child(format!("v{version}")))
                .child(status).child(div().text_color(c.muted_fg).child(bytes))
                .on_click(cx.listener(move|s,_,_,cx|if !selected{s.selected=Some(version.clone());s.retry(cx)})));
        }
        body
    }
    pub(super) fn components(&self,v:&Value,cx:&App)->Div{
        let Some(rows)=v["plugin"]["components"].as_array().filter(|x|!x.is_empty()) else{return div().child("暂无插件组件")};
        let mut body=v_flex().min_w_0();
        for row in rows{
            let kind=match row["type"].as_str(){
                Some("app")=>"应用",Some("skill")=>"技能",Some("connector")=>"连接器",Some("runtime")=>"运行时",_=>"能力"
            };
            body=body.child(fact(kind,row["key"].as_str().unwrap_or_default(),cx));
        }
        let rights=&v["plugin"]["permissions"];
        for (title,field) in [("读取",&rights["workspace"]["read"]),("写入",&rights["workspace"]["write"]),
            ("网络",&rights["network"]["connectDomains"]),("资源",&rights["network"]["resourceDomains"]),
            ("内嵌页面",&rights["network"]["frameDomains"]),("基础地址",&rights["network"]["baseUriDomains"])] {
            let values=field.as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
            if !values.is_empty(){body=body.child(fact(title,&values.join(" · "),cx));}
        }
        body
    }
    pub(super) fn targets(&self,rows:&Value,cx:&Context<Self>)->Div{
        let Some(result)=&self.agents else{return div().child("正在读取安装目标…")};
        let Ok(agents)=result else{return div().child(Button::new("retry-market-targets").outline().label("加载失败，重试")
            .on_click(cx.listener(|s,_,_,cx|s.read_agents(cx))))};
        let Some(targets)=rows.as_array().filter(|v|!v.is_empty()) else{return div().child("暂无安装目标")};
        v_flex().children(targets.iter().filter_map(Value::as_str).map(|id|{
            let agent=agents.iter().find(|v|v.agent_type==id);
            let name=crate::session_manager::builtin_name(id).or_else(||agent.map(|v|v.name.as_str())).unwrap_or("智能体");
            let version=agent.and_then(|v|v.installed_version.as_deref()).unwrap_or("—");
            fact(name,version,cx)
        }))
    }
}
