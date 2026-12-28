use crate::{appearance::Colors, service::Service, workspace::Workspace};
use gpui_kit::{assets::IconName, component::{button::{Button, ButtonVariants}, checkbox::Checkbox, h_flex, input::{Input,InputEvent,InputState},menu::{ContextMenuExt,PopupMenu,PopupMenuItem},select::{Select,SelectItem,SelectState,SearchableVec,SelectEvent},v_flex, Disableable, Icon},prelude::FluentBuilder,*};
use serde::Deserialize;
use serde_json::{json,Value};
use std::{collections::HashSet,path::PathBuf,time::Duration};
#[path="resource_page_view.rs"] mod view;
#[path="resource_page_cards.rs"] mod cards;
#[path="resource_page_actions.rs"] mod actions;
#[path="resource_sidebar.rs"] mod sidebar;
#[cfg(windows)]
#[path = "resource_thumbnails.rs"] mod thumbnails;
use sidebar::Sidebar;

const PAGE_SIZE:usize=24;
#[derive(Clone)] struct Session(i32,SharedString);
impl SelectItem for Session {
 type Value=i32;
 fn value(&self)->&i32{&self.0}
 fn title(&self)->SharedString{self.1.clone()}
 fn matches(&self,q:&str)->bool{self.1.to_lowercase().contains(&q.to_lowercase()) || self.0.to_string().contains(q)}
}
type Options=SearchableVec<Session>;
#[derive(Clone,Deserialize)] #[serde(rename_all="camelCase")]
struct Item {
 #[serde(flatten)] artifact:crate::search::Artifact,
 created_at:String, folder_id:i32, agent_type:Option<String>,
 #[serde(default)] last_checked_at:String
}
#[derive(Default,Deserialize)] struct Page {items:Vec<Item>,total:usize}
struct Resources{
 sidebar:Option<Sidebar>,
 api:Service,owner:WeakEntity<Workspace>,query:Entity<InputState>,sessions:Entity<SelectState<Options>>,
 session_count:usize,session:i32,page:usize,items:Page,grid:bool,loading:bool,refreshing:bool,
 selected:HashSet<i64>,error:Option<String>,generation:u64,debounce:Option<Task<()>>, reload_pending:bool,
 delete_busy:bool, watch:Option<Task<()>>,width:f32,
 operations:Entity<crate::reply_artifacts::ArtifactOperations>,
 image_cache:Entity<RetainAllImageCache>,
 #[cfg(windows)] covers:thumbnails::Covers,
}
impl Workspace {
 pub(crate) fn open_resources(&mut self,w:&mut Window,cx:&mut Context<Self>){
    let Some(api)=self.api.clone() else{return;};
    if self.page_view.as_ref().is_some_and(|(title,_)|title=="资源区"){return;}
    self.file_task.take();self.page_request.take();self.preview.take();
    let owner=cx.weak_entity();
    let sessions=self.sessions.iter().map(|s|Session(s.id,s.title.as_deref().filter(|t|!t.is_empty()).unwrap_or("未命名会话").to_owned().into())).collect();
    let page=cx.new(|cx| Resources::new((api,owner,sessions,None),w,cx));
    self.page_view=Some(("资源区".into(),crate::workspace_pages::Page::Native(page.into())));
    cx.notify();
 }
}
impl Resources{
 fn new((api,owner,mut options,sidebar):(Service,WeakEntity<Workspace>,Vec<Session>,Option<Sidebar>),w:&mut Window,cx:&mut Context<Self>)->Self{
    let session_count=options.len();
    options.insert(0,Session(0,"全部会话".into()));
    let query=cx.new(|cx|InputState::new(w,cx).placeholder("搜索文件名、路径或会话"));
    let sessions=cx.new(|cx|SelectState::new(Options::new(options),Some(gpui_kit::component::IndexPath::default()),w,cx).searchable(true));
    cx.subscribe(&query,|s:&mut Self,_,e:&InputEvent,cx|if matches!(e,InputEvent::Change){
        s.debounce=Some(cx.spawn(async move|v,cx|{
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let _=v.update(cx,|s,cx|{s.page=1;s.load(false,cx);});
        }));
    }).detach();
    cx.subscribe(&sessions,|s:&mut Self,_,e:&SelectEvent<Options>,cx|{let SelectEvent::Confirm(id)=e;
        if s.session!=id.unwrap_or(0){s.session=id.unwrap_or(0);s.page=1;s.load(false,cx);}
    }).detach();
    let operations=cx.new(|cx|crate::reply_artifacts::ArtifactOperations::new(api.clone(),owner.clone(),cx));
    cx.observe(&operations,|_,_,cx|cx.notify()).detach();
    let session=sidebar.as_ref().map_or(0,|p|p.conversation);
    let mut s=Self{api,owner,query,sessions,session_count,session,sidebar,page:1,items:Default::default(),grid:true,loading:true,refreshing:false,selected:Default::default(),error:None,generation:0,debounce:None,reload_pending:false,delete_busy:false,watch:None,width:0.,operations,image_cache:RetainAllImageCache::new(cx),#[cfg(windows)] covers:Default::default()};
    #[cfg(windows)]
    cx.on_release(|s:&mut Self,cx| s.covers.clear(cx)).detach();
    s.load(false,cx);s.watch(cx);s
 }
 fn load(&mut self,background:bool,cx:&mut Context<Self>){
    if background && (self.loading || self.refreshing){self.reload_pending=true;return;}
    self.generation+=1;let g=self.generation;
    let query=self.query.read(cx).value();
    let page_size=if self.sidebar.is_some(){sidebar::PAGE_LIMIT}else{PAGE_SIZE};
    let mut args=json!({"conversationId":(self.session>0).then_some(self.session),"search":query.trim(),"latestTurnOnly":false,"page":self.page,"pageSize":page_size});
    if let Some(side)=self.sidebar.as_ref().filter(|_|self.session>0){args["folderId"]=json!(side.folder);}
    let task=self.api.read_async::<Page>(cx.background_executor(),"list_task_artifacts",args);
    self.loading=!background;self.refreshing=background;self.error=None;
    cx.spawn(async move|view,cx|{
        let result=task.await;
        let _=view.update(cx,|s,cx|{
            if s.generation!=g{return;}
            s.loading=false;s.refreshing=false;
            match result{
                Ok(page)=>{s.selected.retain(|id|page.items.iter().any(|i|i.artifact.id==*id));
                    if s.items.items.iter().map(|i|(&i.artifact.id,&i.artifact.path,&i.last_checked_at,&i.artifact.status))
                        .ne(page.items.iter().map(|i|(&i.artifact.id,&i.artifact.path,&i.last_checked_at,&i.artifact.status))) || !background {
                        s.image_cache=RetainAllImageCache::new(cx);
                        #[cfg(windows)]
                        s.covers.clear(cx);
                    }
                    s.items=page;let last=s.items.total.div_ceil(page_size).max(1);
                    if s.page>last{s.page=last;s.load(false,cx);return;}}
                Err(e)=>s.error=Some(e)
            }
            if std::mem::take(&mut s.reload_pending){s.load(true,cx);}
            cx.notify();
        });
    }).detach();cx.notify();
 }
 fn watch(&mut self,cx:&mut Context<Self>){
    let api=self.api.clone();
    self.watch=Some(cx.spawn(async move|view,cx|{
       let mut socket=None;
       loop{
           let client=api.clone();
           let (next,changed)=cx.background_executor().spawn(async move{
               crate::automation_page::read_change(client,socket,"task-artifact://changed").await
           }).await;
           socket=next;
           if changed {if view.update(cx,|s,cx|s.load(true,cx)).is_err(){break;}}
           if socket.is_none(){cx.background_executor().timer(Duration::from_secs(2)).await;}
       }
    }));
 }
}
