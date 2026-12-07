use super::*;

impl Resources {
    pub(super) fn preview(&self,item:&Item,w:&mut Window,cx:&mut Context<Self>){
        let item=item.clone();
        let _=self.owner.update(cx,|workspace,cx|workspace.open_resource_artifact(item.artifact,item.folder_id,w,cx));
    }
    pub(super) fn menu(mut menu:PopupMenu,(owner,item):(WeakEntity<Self>,Item),_:&App)->PopupMenu{
        let a=&item.artifact;
        let target=item.clone();
        let view=owner.clone();
        menu=menu.item(PopupMenuItem::new("预览").on_click(move|_,w,cx|{
            let _=view.update(cx,|s,cx|s.preview(&target,w,cx));
        }));
        if a.status=="available"{
            let path=a.path.clone();let web=a.kind=="url";
            menu=menu.item(PopupMenuItem::new(if web{"打开链接"}else{"使用默认应用打开"}).on_click(move|_,_,cx|{
                if web{
                    if url::Url::parse(&path).is_ok_and(|u|matches!(u.scheme(),"http"|"https")){cx.open_url(&path);}
                }else{cx.open_with_system(std::path::Path::new(&path));}
            }));
            if !web {
                let path=a.path.clone();
                menu=menu.item(PopupMenuItem::new("在文件管理器中显示").on_click(move|_,_,cx|cx.reveal_path(std::path::Path::new(&path))));
            }
        }
        for (label,value) in [("复制名称",a.display_name.clone()),(if a.kind=="url"{"复制链接"}else{"复制路径"},a.path.clone())] {
            menu=menu.item(PopupMenuItem::new(label).on_click(move|_,_,cx|cx.write_to_clipboard(ClipboardItem::new_string(value.clone()))));
        }
        menu.separator().item(PopupMenuItem::new("删除").on_click(move|_,w,cx|{
            let _=owner.update(cx,|s,cx|s.delete(vec![item.clone()],w,cx));
        }))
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
