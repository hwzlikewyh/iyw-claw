use crate::{composer_content::PromptDraft, workspace::Workspace};
use gpui_kit::{
    component::input::InputContent,
    *,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Behavior {
    #[default]
    Smart,
    Interrupt,
    Queue,
}
impl Behavior {
    pub const ALL: [Self; 3] = [Self::Smart, Self::Interrupt, Self::Queue];
    pub fn label(self) -> &'static str {
        match self {
            Self::Smart => "智能选择",
            Self::Interrupt => "始终打断",
            Self::Queue => "始终排队",
        }
    }
    fn path() -> Result<PathBuf, String> {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("iyw-claw-gpui-workspace/message-queue-behavior.json"))
            .ok_or("无法定位工作台偏好目录".into())
    }
    fn load() -> Self {
        Self::path()
            .ok()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(self) -> Result<(), String> {
        std::fs::write(Self::path()?, serde_json::to_vec(&self).map_err(|e| e.to_string())?)
            .map_err(|e| format!("无法保存回复时发送设置：{e}"))
    }
}
#[derive(Default)]
pub(crate) struct Delivery {
    pub behavior: Behavior,
    pub commands: Vec<String>,
    pub share_available: bool,
    pub submitting: bool,
    retry: Option<(i32, InputContent, String)>,
}
impl Delivery {
    pub fn load() -> Self {
        Self { behavior: Behavior::load(), ..Default::default() }
    }
    pub fn reset(&mut self) {
        self.commands.clear();
        self.retry = None;
        self.submitting = false;
    }
    pub fn sync(&mut self, data: &Value) {
        self.commands = data["available_commands"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["name"].as_str().map(str::to_owned))
            .collect();
    }
}
impl Workspace {
    pub(crate) fn submit_followup(&mut self, draft: PromptDraft, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending || self.uploading || self.delivery.submitting || draft.blocks.is_empty() {
            return;
        }
        let (Some(conn), Some(chat), Some(api)) =
            (self.connection.clone(), self.selected.clone(), self.api.clone())
        else {
            return;
        };
        let mode = self.selector_selection().mode;
        let folder = self.project.as_ref().map(|p| p.path.clone());
        let behavior = self.delivery.behavior;
        let id = self
            .delivery
            .retry
            .as_ref()
            .filter(|(cid, content, _)| *cid == chat.id && *content == draft.content)
            .map(|(_, _, id)| id.clone())
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        self.delivery.retry = Some((chat.id, draft.content.clone(), id.clone()));
        self.delivery.submitting = true;
        let epoch = self.epoch;
        cx.spawn_in(w,async move |view,cx|{
            let original=draft.content;
            let result=cx.background_executor().spawn(async move{
                api.require_account()?;
                if let Some(plugin)=draft.plugin {plugin.prepare(&api,(chat.id,&chat.agent_type,folder.as_deref().ok_or("工作目录不可用")?))?;}
                if let Some(skill)=draft.skill {api.prepare_scenario(&skill,&chat.agent_type,folder.as_deref())?;}
                let blocks=crate::attachment::wire_blocks(&api,draft.blocks)?;
                api.call::<Value>("submit_agent_input",json!({"connectionId":conn,"conversationId":chat.id,"messageId":id,"payload":{"blocks":blocks,"display_text":draft.display,"mode_id":mode,"delivery":behavior}}))
            }).await;
            let _=view.update_in(cx,|s,w,cx|{
                if s.epoch!=epoch{return;}
                s.delivery.submitting=false;
                match result{
                    Ok(item) if item["status"]!="failed"=>{
                        s.delivery.retry=None;
                        if s.draft.read(cx).content()==original{s.draft.update(cx,|q,cx|q.set_value("",w,cx));}
                        s.status=if item["status"]=="consumed"{"消息已送达"}else{"消息已提交"}.into();
                    }
                    Ok(item)=>s.status=item["last_error"].as_str().unwrap_or("发送失败，草稿已保留").into(),
                    Err(err)=>s.status=err,
                };cx.notify();
            });
        }).detach();
        cx.notify();
    }
}
