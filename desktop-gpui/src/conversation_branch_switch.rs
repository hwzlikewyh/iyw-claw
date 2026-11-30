use crate::{
    service::{Project, Service},
    workspace::Workspace,
};
use gpui_kit::*;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
struct Resolution {
    folder_id: Option<i32>,
    path: Option<String>,
}

fn switch(api: Service, folder: Project, selection: (String, bool)) -> Result<Project, String> {
    let (name, remote) = selection;
    let branch = if remote { name.split_once('/').map_or(name.as_str(), |(_, b)| b) } else { &name };
    if branch.is_empty() || branch.starts_with('-') {
        return Err("分支名称无效".into());
    }
    if !remote {
        let location: Resolution =
            api.call("resolve_worktree_folder", json!({"repoPath":folder.path,"branch":branch}))?;
        if let Some(path) = location.path {
            return match location.folder_id {
                Some(id) if id == folder.id => Ok(folder),
                Some(id) => api.call("open_folder_by_id", json!({"folderId":id})),
                None => api.call(
                    "open_worktree_folder",
                    json!({"path":path,"sourceFolderId":folder.parent_id.unwrap_or(folder.id)}),
                ),
            };
        }
    }
    let mut root: Project = match folder.parent_id {
        Some(id) => api.call("open_folder_by_id", json!({"folderId":id}))?,
        None => folder,
    };
    api.call::<Value>("git_checkout", json!({"path":root.path,"branchName":branch}))?;
    root.git_branch = Some(branch.to_owned());
    Ok(root)
}

impl Workspace {
    pub(super) fn select_branch(
        &mut self,
        folder: Project,
        selection: (String, bool),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.pending || self.composer_folder().map(|p| p.id) != Some(folder.id) {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let origin = (folder.id, self.epoch);
        self.pending = true;
        self.status = format!("正在切换到 {}", selection.0);
        cx.notify();
        cx.spawn_in(w, async move |owner, cx| {
            let result = cx.background_executor().spawn(async move { switch(api, folder, selection) }).await;
            let _ = owner.update_in(cx, |s, w, cx| {
                s.pending = false;
                if s.epoch != origin.1 || s.composer_folder().map(|p| p.id) != Some(origin.0) {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(target) => {
                        let changed = target.id != origin.0;
                        if let Some(p) = s.projects.iter_mut().find(|p| p.id == target.id) {
                            *p = target.clone()
                        } else {
                            s.projects.push(target.clone())
                        }
                        if changed {
                            s.change_composer_folder(Some(target), w, cx)
                        } else {
                            s.project = Some(target)
                        }
                        s.status.clear();
                    }
                    Err(error) => s.status = error,
                }
                cx.notify();
            });
        })
        .detach();
    }
}
