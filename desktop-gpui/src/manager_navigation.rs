use super::*;
impl Manager {
    pub(super) fn open_row(&mut self, row: Row, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if owner.read(cx).pending || owner.read(cx).busy {
            self.error = Some("当前会话正在提交，请稍后重试".into());
            cx.notify();
            return;
        }
        let chat = row.kind == "chat";
        let known = owner
            .read(cx)
            .projects
            .iter()
            .any(|p| p.id == row.chat.folder_id);
        let command = if known || chat {
            "get_folder"
        } else {
            "open_folder_by_id"
        };
        let api = self.api.clone();
        self.pending = true;
        cx.spawn_in(w, async move |view, cx| {
            let id = row.chat.folder_id;
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Project>(command, json!({"folderId":id})) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.pending = false;
                match result {
                    Ok(folder) => {
                        let opened = s.owner.update(cx, |o, cx| {
                            if o.busy || o.pending {
                                return false;
                            }
                            if !chat && !o.projects.iter().any(|p| p.id == folder.id) {
                                o.projects.push(folder.clone());
                            }
                            o.select_project(folder, w, cx);
                            o.select(row.chat, w, cx);
                            o.home.independent = chat;
                            true
                        });
                        if opened.unwrap_or(false) {
                            if let Some(m) = &s.modal {
                                NativeDialog::dismiss(m, w, cx);
                            }
                        } else {
                            s.error = Some("当前会话正在提交，请稍后重试".into());
                        }
                    }
                    Err(e) => s.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
