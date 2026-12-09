use super::*;
use gpui_kit::component::input::InlineToken;
use serde_json::{json, Value};
use std::path::{Component, Path};

#[derive(Clone)]
pub(super) enum Candidate {
    Skill(Choice),
    Command(String),
    Link(String, String),
    File(String, std::path::PathBuf, bool),
}
impl Candidate {
    pub(super) fn label(&self) -> &str {
        match self { Self::Skill(s) => s.label(), Self::Command(s) | Self::Link(s, _) | Self::File(s, _, _) => s }
    }
    pub(super) fn apply(self, s: &mut Workspace, w: &mut Window, cx: &mut Context<Workspace>) -> Result<(), String> {
        match self {
            Self::Skill(skill) => skill.insert(s,w,cx),
            Self::Command(cmd) => { s.draft.update(cx,|f,cx| f.replace(&format!("/{cmd} "), w,cx)); Ok(()) }
            Self::File(label,path,directory) => {
                let path=path.to_string_lossy().into_owned();
                s.insert_attachment(&crate::attachment::Attachment{id:uuid::Uuid::new_v4().to_string(),name:label,
                    source:path.clone(),path,image:false,directory},w,cx);
                Ok(())
            }
            Self::Link(label,uri) => {
                let escaped=label.replace('\\',"\\\\").replace('[',"\\[").replace(']',"\\]");
                let token=InlineToken::new(uri.clone(),format!("[@{escaped}]({uri})")).with_label(label);
                s.draft.update(cx,|f,cx|f.replace_with_token(token,w,cx)).map_err(|e|e.to_string())
            }
        }
    }
}
impl ComposerField {
    pub(super) fn load_references(&mut self, trigger: char, cx: &mut Context<Self>) {
        let Some(owner)=self.owner.upgrade() else{return};
        let s=owner.read(cx);
        let mut choices=Vec::new();
        if trigger=='/' {
            if s.side_eligible(){choices.push(Candidate::Command("btw".into()));}
            for name in &s.delivery.commands {
                let name=name.trim_start_matches('/');
                if !name.is_empty() && name!="using-superpowers" && !(name=="btw" && s.side_eligible()) {
                    choices.push(Candidate::Command(name.into()));
                }
            }
        } else {
            choices.extend(s.sessions.iter().map(|item|{
                let title=item.title.as_deref().filter(|t|!t.trim().is_empty()).map(str::to_owned).unwrap_or_else(||format!("#{}",item.id));
                Candidate::Link(title,format!("iyw-claw://session/{}",item.id))
            }));
            choices.extend(s.agents.iter().map(|a|Candidate::Link(a.name.clone(),format!("iyw-claw://agent/{}",a.agent_type))));
        }
        self.suggestions.extra=choices.into_iter().map(|c|{let key=c.label().to_lowercase();(c,key)}).collect();
        let menu=&mut self.suggestions;
        if trigger!='@' || menu.file_loading || menu.file_time.is_some_and(|t|t.elapsed()<CACHE_AGE){return;}
        let scope=menu.scope.clone();
        let Some(api)=menu.api.clone() else{return};
        let Some(path)=scope.path.clone() else{return};
        menu.file_loading=true;
        let pending=cx.background_executor().spawn(async move{
            let data:Vec<Value>=api.call("get_file_tree",json!({"path":path,"maxDepth":10}))?;
            let mut choices=Vec::new();
            collect(&data,Path::new(&path),&mut choices);
            Ok::<_,String>(choices)
        });
        cx.spawn(async move|field,cx|{
            let result=pending.await;
            let _=field.update(cx,|s,cx|{
                if s.suggestions.scope!=scope{return;}
                s.suggestions.file_loading=false;
                if let Ok(rows)=result {s.suggestions.files=rows;s.suggestions.file_time=Some(Instant::now());s.suggestions.filter();}
                cx.notify();
            });
        }).detach();
    }
}
fn collect(nodes:&[Value],root:&Path,out:&mut Vec<(Candidate,String)>) {
    for node in nodes {
        let Some(value)=node["path"].as_str() else{continue};
        let rel=Path::new(value);
        if !rel.components().all(|c|matches!(c,Component::Normal(_))) || node["name"]==".gitignore" {continue;}
        out.push((Candidate::File(value.to_owned(),root.join(rel),node["kind"]=="dir"),value.to_lowercase()));
        if let Some(kids)=node["children"].as_array(){collect(kids,root,out);}
    }
}
