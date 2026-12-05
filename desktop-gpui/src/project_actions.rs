use super::*;
use serde_json::{json, Value};

impl Workspace {
    pub(crate) fn save_project_setting(
        &self,
        (id, command): (i32, &'static str),
        (key, value): (&'static str, Value),
        cx: &mut Context<Self>,
    ) {
        self.run(
            cx,
            move |api| api.call::<Project>(command, json!({"folderId":id,key:value})),
            |s, result, cx| {
                match result {
                    Ok(project) => {
                        if let Some(existing) = s.projects.iter_mut().find(|p| p.id == project.id) {
                            *existing = project.clone();
                        }
                        if s.project.as_ref().is_some_and(|p| p.id == project.id) {
                            s.project = Some(project);
                        }
                        s.rebuild_tree();
                    }
                    Err(e) => s.status = format!("保存项目设置失败：{e}"),
                }
                cx.notify();
            },
        );
    }

    pub(crate) fn import_project_sessions(&mut self, id: i32, cx: &mut Context<Self>) {
        self.status = "正在导入本地会话…".into();
        self.run(
            cx,
            move |api| api.call::<Value>("import_local_conversations", json!({"folderId":id})),
            |s, result, cx| match result {
                Ok(r) => {
                    s.status = format!(
                        "已导入 {} 个会话，更新 {} 个会话",
                        r["imported"].as_u64().unwrap_or(0),
                        r["updated"].as_u64().unwrap_or(0)
                    );
                    s.reload(cx);
                }
                Err(e) => s.status = format!("导入本地会话失败：{e}"),
            },
        );
    }

    pub(crate) fn remove_project_from_workspace(
        &mut self,
        project: Project,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.busy {
            return;
        }
        let question = w.prompt(
            PromptLevel::Warning,
            "从工作区移除项目",
            Some(&format!(
                "移除“{}”并关闭它的会话标签？文件和历史会话会保留。",
                project.name
            )),
            &["取消", "移除"],
            cx,
        );
        let Some(api) = self.api.clone() else { return };
        cx.spawn_in(w, async move |owner, cx| {
            if question.await.ok() != Some(1) {
                return;
            }
            let ready = owner
                .update(cx, |s, _| !s.pending && !s.busy)
                .unwrap_or(false);
            if !ready {
                return;
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>(
                        "remove_folder_from_workspace",
                        json!({"folderId":project.id}),
                    )
                    .map(|_| project.id)
                })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| match result {
                Ok(id) => {
                    s.close_project_tabs(id, w, cx);
                    s.reload(cx);
                }
                Err(e) => {
                    s.status = format!("移除项目失败：{e}");
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn close_project_tabs(&mut self, id: i32, w: &mut Window, cx: &mut Context<Self>) {
        let draft_project = if self.selected.is_none() {
            self.project.as_ref()
        } else {
            self.tabs.draft.as_ref().and_then(|d| d.project.as_ref())
        };
        let close_draft = draft_project.is_some_and(|p| p.id == id);
        let ids: Vec<_> = self
            .tabs
            .contexts
            .iter()
            .filter(|(_, (project, _))| project.id == id)
            .map(|(&id, _)| id)
            .collect();
        if close_draft {
            self.close_tab(None, w, cx);
        }
        for id in ids {
            self.close_tab(Some(id), w, cx);
        }
    }
}

pub(super) fn theme_name(raw: Option<&str>) -> &'static str {
    let raw = raw.unwrap_or("inherit").to_ascii_lowercase();
    if let Some(&name) = crate::appearance_palette::PRESETS
        .iter()
        .find(|&&p| p == raw)
    {
        return name;
    }
    match raw.as_str() {
        "#ef4444" => "red",
        "#f97316" => "orange",
        "#eab308" => "yellow",
        "#84cc16" | "#22c55e" => "green",
        "#06b6d4" => "blue",
        "#8b5cf6" => "violet",
        "#d946ef" | "#ec4899" => "rose",
        _ => "inherit",
    }
}
