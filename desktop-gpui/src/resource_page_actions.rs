use super::*;

impl Resources {
    pub(super) fn preview(&self,item:&Item,w:&mut Window,cx:&mut Context<Self>){
        let item=item.clone();
        let images=self.items.items.iter().filter(|i|super::cards::kind(i).0=="图片" && i.artifact.status=="available")
            .map(|i|i.artifact.clone().into()).collect();
        let _=self.owner.update(cx,|workspace,cx|{
            if self.sidebar.is_some() && workspace.preview_design_item(&item.artifact,w,cx){return;}
            workspace.open_resource_artifact((item.artifact,item.folder_id,images,false),w,cx)
        });
    }
    pub(super) fn menu(mut menu:PopupMenu,(owner,item):(WeakEntity<Self>,Item),cx:&mut App)->PopupMenu{
        let target=item.clone();
        let view=owner.clone();
        menu=menu.item(PopupMenuItem::new("预览")
            .icon(crate::sidebar_controls::icon(include_bytes!("../assets/resources/PanelsTopLeft.svg"),16.))
            .on_click(move|_,w,cx|{
            let _=view.update(cx,|s,cx|s.preview(&target,w,cx));
        }));
        let Some(page)=owner.upgrade() else{return menu;};
        #[cfg(windows)]
        if item.artifact.kind == "file" && item.artifact.status == "available"
            && PathBuf::from(&item.artifact.path).extension().is_some_and(|e|
                e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
        {
            let view = page.read(cx).owner.clone();
            let target = item.clone();
            menu = menu.item(PopupMenuItem::new("原生阅读")
                .icon(Icon::from(IconName::BookOpenText).size_4())
                .on_click(move |_, w, cx| {
                    let _ = view.update(cx, |s, cx| {
                        s.open_resource_artifact((target.artifact.clone(),target.folder_id,vec![],true),w,cx);
                    });
                }));
        }
        let operations=page.read(cx).operations.clone();
        menu=operations.update(cx,|s,cx|s.menu(menu,item.artifact.clone().into(),cx));
        let delete_item=item.clone();
        menu=menu.item(PopupMenuItem::new("删除").icon(Icon::from(IconName::Trash)).on_click(move|_,w,cx|{
            let _=owner.update(cx,|s,cx|s.delete(vec![delete_item.clone()],w,cx));
        }));
        operations.update(cx,|s,cx|s.channel_menu(menu,item.artifact.into(),cx))
    }
    pub(super) fn delete(&mut self,items:Vec<Item>,w:&mut Window,cx:&mut Context<Self>) {
        let Some(first)=items.first() else{return;}; if self.delete_busy{return;}
        let conversation=first.artifact.conversation_id;
        if items.iter().any(|i|i.artifact.conversation_id!=conversation){
            let _ = w.prompt(PromptLevel::Info,"请选择同一会话的成果",None,&["确定"],cx);return;
        }
        let ids:Vec<_>=items.iter().map(|i|i.artifact.id).collect();
        let count=ids.len();self.delete_busy=true;cx.notify();
        let confirm=w.prompt(PromptLevel::Warning,"删除成果",Some(&format!("确定删除选中的 {count} 项成果？")), &["取消","删除"],cx);
        let api=self.api.clone();
        cx.spawn_in(w,async move|view,cx|{
            let confirmed=confirm.await.ok()==Some(1);
            let result=if confirmed {api.read_async::<Value>(cx.background_executor(),"delete_task_artifacts",json!({"conversationId":conversation,"artifactIds":ids})).await.map(|_|())}else{Ok(())};
            let _=view.update_in(cx,|s,w,cx|{
                s.delete_busy=false;
                match result{Ok(()) if confirmed=>{s.selected.clear();s.load(true,cx);},Err(error)=>{let _ = w.prompt(PromptLevel::Warning,"删除成果失败",Some(&error),&["确定"],cx);},_=>{}}
                cx.notify();
            });
        }).detach();
    }
}
