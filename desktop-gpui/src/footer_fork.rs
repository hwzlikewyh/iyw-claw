use crate::workspace::Workspace;
use gpui_kit::*;
use serde_json::{json,Value};
impl Workspace{
 pub(crate) fn can_fork(&self)->bool{
    self.fork_available && !self.fork_pending && !self.pending && !self.busy && !self.streaming
      && !self.delivery.submitting(self.selected.as_ref().map(|c|c.id)) && self.connection.as_ref().zip(self.selected.as_ref()).is_some_and(|(binding,c)|self.api.as_ref().is_some_and(|api|api.owns_connection(c.id,binding)))
 }
 pub(crate) fn fork_at(&mut self,(session,message):(String,String),cx:&mut Context<Self>){
    if !self.can_fork(){return;}
    let (Some(chat),Some(conn))=(self.selected.clone(),self.connection.clone())else{return};
    let id=chat.id;let epoch=self.epoch;
    self.fork_pending=true;cx.notify();
    self.run(cx,move|api|api.call::<Value>("acp_fork",json!({"connectionId":conn,"conversationId":id,"folderId":chat.folder_id,"target":{"sessionId":session,"messageId":message}})),move|s,result,cx|{
        s.refresh_sidebar(cx);
        if epoch!=s.epoch||!s.active(id){return;}
        s.fork_pending=false;
        match result{
          Ok(v)=>{if let Some(fork)=v["forkedSessionId"].as_str(){
              if let Some(chat)=&mut s.selected{chat.external_id=Some(fork.into());}
              if let Some((_,chat))=s.tabs.contexts.get_mut(&id){chat.external_id=Some(fork.into());}
              s.history.clear();s.tail.clear();s.before=0;s.failure=Default::default();s.load_history(false,cx);
              if let Some(conn)=s.connection.clone(){s.observe(id,conn,cx);}
          }else{s.status="分叉回执缺少会话标识".into();}},
          Err(e)=>s.status=e,
        }
    });
 }
}
