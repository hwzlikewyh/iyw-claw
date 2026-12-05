use super::*;
use crate::service::{Conversation, Project};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub(crate) struct DraftDirectory(Arc<Mutex<Option<String>>>);

impl DraftDirectory {
    // 只在后台线程申请。面板和首次发送即使同时到达，也只领取一个后端目录。
    pub(crate) fn resolve(&self, api: &Service) -> Result<String, String> {
        let mut slot = self.0.lock().map_err(|_| "草稿目录不可用")?;
        if let Some(path) = slot.as_ref() {
            return Ok(path.clone());
        }
        let result: Value = api.call("create_chat_dir", json!({}))?;
        let path = result["path"]
            .as_str()
            .filter(|v| !v.is_empty())
            .ok_or("后端未返回草稿目录")?;
        *slot = Some(path.to_owned());
        Ok(path.to_owned())
    }
}

impl ToolSurface {
    pub(super) fn reply_draft_directory(&self, request: &str, cx: &mut Context<Self>) {
        let (Ok(request), Some(directory), Some(api)) = (
            uuid::Uuid::parse_str(request),
            self.draft_directory.clone(),
            self.api.clone(),
        ) else {
            return;
        };
        cx.spawn(async move |view, cx| {
            let result = cx.background_executor().spawn(async move { directory.resolve(&api) }).await;
            let _ = view.update(cx, |s, cx| {
                let detail = match result {
                    Ok(path) => json!({"path":path}),
                    Err(error) => json!({"error":error}),
                };
                if let Some(web) = &s.web {
                    let script = format!("window.dispatchEvent(new CustomEvent('gpui-draft-directory-{request}',{{detail:{detail}}}))");
                    if let Err(err) = web.read(cx).raw().evaluate_script(&script) {
                        eprintln!("插件草稿目录回传失败：{err}");
                    }
                }
            });
        }).detach();
    }

    pub(crate) fn bind_draft(&mut self, folder: &Project, item: &Conversation, cx: &App) {
        if self.tool != Tool::Auxiliary || self.scope.1.is_some() || self.agent != item.agent_type {
            return;
        }
        self.scope = (Some(folder.id), Some(item.id));
        self.promotion = Some(
            json!({"view":self.key,"folder":folder.id,"conversation":item.id,
            "agent":item.agent_type,"directory":folder.path,"title":item.title}),
        );
        self.flush_promotion(cx);
    }

    pub(super) fn flush_promotion(&self, cx: &App) {
        if let (Some(data), Some(web)) = (&self.promotion, &self.web) {
            let script = format!("window.__IYW_BOUND_DRAFT__={data};window.dispatchEvent(new Event('gpui-bind-draft'))");
            if let Err(err) = web.read(cx).raw().evaluate_script(&script) {
                eprintln!("绑定插件草稿面板失败：{err}");
            }
        }
    }
}
