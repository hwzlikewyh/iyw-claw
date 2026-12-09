use crate::{attachment::Payloads, chat_failure::ChatFailure, service::{Conversation,Project}, workspace::Workspace, workspace_tabs::TabId};
use gpui_kit::{base::Button, assets::IconName, component::{h_flex,v_flex,tooltip::Tooltip,Icon}, prelude::FluentBuilder,*};
use gpui_kit::component::input::InputContent;
pub(crate) struct Panes {
    pub secondary:bool, pub detached:bool, pub tiled:bool,
    down:bool, children:Vec<Entity<Workspace>>, parent:Option<WeakEntity<Workspace>>,
}
impl Panes {
    pub fn new(secondary:bool)->Self {Self{secondary,detached:false,tiled:false,down:false,children:vec![],parent:None}}
}
struct Transfer {
    context:Option<(Project,Conversation)>, folder:Option<Project>, agent:String, input:InputContent, images:Payloads,
    completion:Vec<crate::turn_completion::Completion>,
}
impl Workspace {
    pub(crate) fn arrange_conversations(&self, content: Div, cx: &Context<Self>) -> Div {
        let main = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.tab_strip(cx))
            .child(content);
        if self.panes.children.is_empty() {
            return main;
        }
        // 横向分屏沿纵轴拉伸，使每个组的标签栏贴在自己的上边缘。
        let mut group = div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .items_stretch()
            .when(self.panes.down, |group| group.flex_col())
            .child(main);
        for child in &self.panes.children {
            group=group.child(v_flex().flex_1().min_w_0().min_h_0()
                .when(self.panes.down,|p|p.border_t_1()).when(!self.panes.down,|p|p.border_l_1())
                .border_color(crate::appearance::Colors::get(cx).border).child(child.clone()));
        }
        group
    }
    pub(crate) fn split_controls(&self,cx:&Context<Self>)->Div {
        let c=crate::appearance::Colors::get(cx);
        let controls=h_flex().border_l_1().border_color(c.border).px_1().gap(px(2.));
        let button=|label:&'static str,icon:IconName| Button::new(label).accessibility_label(label)
            .size(px(28.)).flex().items_center().justify_center().rounded(px(6.)).text_color(c.muted_fg)
            .hover(move |s|s.bg(c.muted)).child(Icon::from(icon).size(px(14.)))
            .tooltip(move|w,cx|Tooltip::new(label).build(w,cx));
        let mut bar=controls;
        for (down,label,icon) in [(false,"向右分屏",IconName::Columns2),(true,"向下分屏",IconName::Rows2)] {
            bar=bar.child(button(label,icon).on_click(cx.listener(move|s,_,w,cx|s.split_conversation(down,w,cx))));
        }
        if self.panes.parent.is_some() || !self.panes.children.is_empty() {
            bar=bar.child(button("切换分屏方向",IconName::RotateCw).on_click(cx.listener(|s,_,w,cx|s.layout_action(false,w,cx))))
                .child(button("取消当前分屏",IconName::PanelRightClose).on_click(cx.listener(|s,_,w,cx|s.layout_action(true,w,cx))));
        }
        bar
    }
    fn layout_action(&mut self,join:bool,w:&mut Window,cx:&mut Context<Self>) {
        if let Some(parent)=self.panes.parent.clone(){
            let child=cx.entity_id();
            w.defer(cx,move |w,cx|{let _=parent.update(cx,|s,cx|{
                if join{s.join_panes(Some(child),w,cx)}else{s.panes.down=!s.panes.down;cx.notify();}
            });});
        }else if join{self.join_panes(None,w,cx)}else{self.panes.down=!self.panes.down;cx.notify();}
    }
    fn transfer(&self,id:TabId,cx:&App)->Option<Transfer>{
        let context=match id {Some(id)=>Some(self.tabs.contexts.get(&id)?.clone()),None=>None};
        let current=self.tab_id()==id;
        let input=if current{self.draft.read(cx).content()}else if let Some(id)=id{
            self.drafts.get(&id).cloned().unwrap_or_else(||"".into())
        }else{self.tabs.draft.as_ref().map(|d|d.input.clone()).unwrap_or_else(||"".into())};
        let (folder,agent)=match &context{Some((folder,chat))=>(Some(folder.clone()),chat.agent_type.clone()),
            None if !current=>self.tabs.draft.as_ref().map(|tab|(tab.project.clone().filter(|_|!tab.independent),tab.agent.clone()))?,
            None=>(self.project.clone().filter(|_|!self.home.independent),self.agent.clone())};
        let completion=if current{self.history.completions.clone()}else{id.and_then(|k|self.tabs.completions.get(&k)).cloned().unwrap_or_default()};
        Some(Transfer{context,folder,agent,input,images:self.attachments.clone(),completion})
    }
    fn receive(&mut self,t:Transfer,failure:ChatFailure,w:&mut Window,cx:&mut Context<Self>){
        let id=t.context.as_ref().map(|(_,c)|c.id);
        if let Some((folder,chat))=t.context{self.show_sidebar_session(folder,chat,w,cx);}
        else{self.register_tab(None,cx);self.restore_draft_in(Some((t.folder,t.agent)),w,cx);}
        self.attachments.extend(t.images);
        self.draft.update(cx,|d,cx|d.set_value(t.input,w,cx));
        self.failure=failure;
        if id.is_some(){self.history.completions=t.completion;}
        self.retain_attachment_payloads(cx);cx.notify();
    }
    fn child(&self,w:&mut Window,cx:&mut Context<Self>)->Entity<Workspace>{
        let parent=cx.weak_entity();
        cx.new(|cx|{
            let mut s=Workspace::new_view(true,w,cx);
            s.api=self.api.clone();s.projects=self.projects.clone();s.sessions=self.sessions.clone();s.agents=self.agents.clone();
            s.home.account.profile=self.home.account.profile.clone();s.home.account.checked=self.home.account.checked;
            s.project=self.project.clone().filter(|p| !self.home.independent && p.kind!="chat");s.home.independent=s.project.is_none();
            s.agent=self.selector_scope().0;s.panes.parent=Some(parent);s.load_models(false,cx);s
        })
    }
    fn split_conversation(&mut self,down:bool,w:&mut Window,cx:&mut Context<Self>){
        if self.panes.children.len()>=7 {self.status="已达到分屏上限".into();cx.notify();return;}
        let child=self.child(w,cx);self.panes.down=down;self.panes.children.push(child);cx.notify();
    }
    pub(crate) fn toggle_tiles(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.panes.tiled{self.join_panes(None,w,cx);return;}
        if self.busy||self.pending||self.tabs.order.len()<2{return;}
        let active=self.tab_id(); let ids=self.tabs.order.clone();
        for id in ids.into_iter().filter(|id|*id!=active){
            let Some(t)=self.transfer(id,cx) else{continue};
            let child=self.child(w,cx);
            let failure=self.tabs.failures.remove(&id).unwrap_or_default();
            child.update(cx,|s,cx|{s.tabs.order.clear();s.receive(t,failure,w,cx);});
            self.close_moved_tab(id,w,cx);self.panes.children.push(child);
        }
        self.panes.tiled=true;self.panes.down=false;cx.notify();
    }
    fn join_panes(&mut self,one:Option<EntityId>,w:&mut Window,cx:&mut Context<Self>){
        if self.busy||self.pending{return;}
        let list=self.panes.children.clone();
        for child in list.into_iter().filter(|c|one.is_none_or(|id|id==c.entity_id())){
            if child.read(cx).busy||child.read(cx).pending||!child.read(cx).panes.children.is_empty(){continue;}
            let ids=child.read(cx).tabs.order.clone();
            if ids.iter().any(|&id|child.read(cx).delivery.submitting(id)){continue;}
            for id in ids{
                let s=child.read(cx);
                if id.is_none() && self.tabs.order.contains(&None) && s.draft.read(cx).content().text().is_empty(){continue;}
                if self.tabs.order.contains(&id) || self.tabs.order.len()>=8{
                    self.status="请先处理重复的草稿或关闭多余标签".into();cx.notify();return;
                }
                if let Some(t)=s.transfer(id,cx){
                    let failure=child.update(cx,|s,_|s.take_tab_failure(id));
                    self.receive(t,failure,w,cx);
                    child.update(cx,|s,cx|s.close_moved_tab(id,w,cx));
                }
            }
            self.panes.children.retain(|c| c!=&child);
        }
        self.panes.tiled=!self.panes.children.is_empty()&&self.panes.tiled;cx.notify();
    }
    fn take_tab_failure(&mut self,id:TabId)->ChatFailure{
        if self.tab_id()==id{std::mem::take(&mut self.failure)}else{self.tabs.failures.remove(&id).unwrap_or_default()}
    }
    pub(crate) fn detach_chat(&mut self,id:TabId,w:&mut Window,cx:&mut Context<Self>){
        if self.busy||self.pending||self.delivery.submitting(id){return;}
        let Some(t)=self.transfer(id,cx) else{return};
        let title=t.context.as_ref().and_then(|(_,c)|c.title.clone()).unwrap_or_else(||"新建会话".into());
        let api=self.api.clone();let account=self.home.account.profile.clone();let source=cx.weak_entity();
        let options=crate::window_geometry::options(w.display(cx).map(|d|d.id()),(size(px(920.),px(720.)),size(px(400.),px(380.))),cx);
        w.defer(cx,move |w,cx| {
            let Some(owner)=source.upgrade() else{return};
            let ready={let s=owner.read(cx);s.tabs.order.contains(&id)&&!s.busy&&!s.pending&&!s.delivery.submitting(id)};
            if !ready{return;}
            let parent = w.window_handle();
            crate::window_geometry::open(options,cx,move |win,cx| {
                win.set_window_title(&title);
                cx.new(|cx| {let mut s=Workspace::new_view(true,win,cx);s.panes.detached=true;
                    s.api=api;s.home.account.profile=account;s.tabs.order.clear();s})
            },move |result,cx| match result {
                Ok((new_window,child))=>{
                    let moved = parent.update(cx, |_, w, cx| owner.update(cx, |s,cx| {
                        if !s.tabs.order.contains(&id) || s.busy || s.pending || s.delivery.submitting(id) { return None; }
                        let data = s.transfer(id, cx)?;
                        let failure = s.take_tab_failure(id);
                        s.close_moved_tab(id,w,cx);
                        Some((data,failure))
                    })).ok().flatten();
                    let _ = new_window.update(cx, |_, w, cx| match moved {
                        Some((data,failure)) => child.update(cx, |s,cx| s.receive(data,failure,w,cx)),
                        None => w.remove_window(),
                    });
                },
                Err(e)=>owner.update(cx,|s,cx|{s.status=e.to_string();cx.notify();}),
            });
        });
    }
}
