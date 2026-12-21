use crate::{
    attachment::{self, Attachment},
    workspace::Workspace,
};
use gpui_kit::*;
use std::path::PathBuf;

impl Workspace {
    pub(crate) fn pick_attachments(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let epoch = self.epoch;
        let topic = self.displayed_topic();
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("添加文件或图片".into()),
        });
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = picker.await {
                let _ = view.update_in(cx, |s, w, cx| {
                    if s.epoch == epoch && s.displayed_topic() == topic {
                        s.attach_paths(paths, w, cx);
                    }
                });
            }
        })
        .detach();
    }
    pub(crate) fn attach_paths(
        &mut self,
        paths: Vec<PathBuf>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.attach_files((paths, Default::default()), w, cx);
    }
    pub(crate) fn attach_files(
        &mut self,
        (paths, clipboard_images): (Vec<PathBuf>, attachment::ClipboardImages),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.uploading || self.pending || self.busy {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let topic = self.displayed_topic();
        let input = topic.and_then(|id| self.bot_input(id)).unwrap_or_else(|| self.draft.clone());
        let mut sources: std::collections::HashSet<PathBuf> = input
            .read(cx)
            .tokens()
            .iter()
            .filter_map(|span| Attachment::read(span.token()))
            .map(|f| PathBuf::from(f.source))
            .collect();
        let paths: Vec<_> = paths
            .into_iter()
            .filter(|p| sources.insert(p.clone()))
            .collect();
        if paths.is_empty() {
            return;
        }
        let scope = self.selector_scope();
        let choice = self.selector_selection();
        let context = serde_json::json!({
            "sessionId":scope.1.map(|id| format!("conversation-{id}")),
            "resourceContext":{"agentType":scope.0,"modelId":choice.values.get("model")}
        });
        self.uploading = true;
        self.status = "正在准备附件…".into();
        let epoch = self.epoch;
        let account=(self.home.account.profile.user_id.clone(),self.home.account.profile.org_code.clone());
        let source_scope=self.selector_scope();
        let model=choice.values.get("model").cloned();
        cx.spawn_in(w, async move |view, cx| {
            let results = cx
                .background_executor()
                .spawn(async move {
                    let _temporary_files = clipboard_images;
                    paths
                        .into_iter()
                        .map(|path| if topic.is_some() { crate::bot_groups::files::prepare(path) } else { attachment::prepare(&api, path, &context) })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.epoch != epoch {
                    return;
                }
                s.uploading = false;
                let current=&s.home.account.profile;
                if s.displayed_topic() != topic || (current.user_id.clone(),current.org_code.clone())!=account
                    || s.selector_scope()!=source_scope || s.selector_selection().values.get("model")!=model.as_ref() {
                    s.status="附件准备期间账号、会话或模型已变化，请重新添加".into();cx.notify();return;
                }
                let mut failures = Vec::new();
                for result in results {
                    match result {
                        Ok((file, payload)) => {
                            if let Some(payload) = payload {
                                s.attachments.insert(file.id.clone(), payload);
                            }
                            s.insert_attachment(&file, w, cx);
                        }
                        Err(error) => failures.push(error),
                    }
                }
                s.status = failures.join(" · ");
                if topic.is_some() { s.bots.error = (!s.status.is_empty()).then(||s.status.clone()); s.status.clear(); }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(crate) fn insert_attachment(
        &mut self,
        file: &Attachment,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = self.displayed_topic().and_then(|id| self.bot_input(id)).unwrap_or_else(|| self.draft.clone());
        let exists = input.read(cx).tokens().iter().any(|span| {
            Attachment::read(span.token())
                .is_some_and(|a| a.path == file.path || a.source == file.source)
        });
        if exists {
            return;
        }
        let Ok(token) = file.token() else { return };
        input.update(cx, |draft, cx| {
            draft.focus(w, cx);
            if let Err(error) = draft.replace_with_token(token, w, cx) {
                eprintln!("附件引用插入失败：{error}");
                return;
            }
            draft.replace(" ", w, cx);
        });
    }
}
