use super::*;
use serde_json::json;

impl Workspace {
    pub(super) fn tray_action(&mut self, action: &str, w: &mut Window, cx: &mut Context<Self>) {
        match action {
            "tray:show" => {
                self.page_request.take();
                self.page_view.take();
                cx.notify();
            }
            "tray:new" => self.begin_chat(w, cx),
            "tray:settings" => self.settings(w, cx),
            "tray:update" => self.check_update_dialog(w, cx),
            _ => {
                let Some(id) = action
                    .strip_prefix("tray:recent:")
                    .and_then(|s| s.parse::<i32>().ok())
                else {
                    return;
                };
                self.open_tray_project(id, w, cx);
            }
        }
    }
    fn open_tray_project(&mut self, id: i32, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else {
            return;
        };
        if self.busy || self.pending {
            return;
        }
        cx.spawn_in(w, async move |view, cx| {
            let result = api
                .read_async::<crate::service::Project>(
                    cx.background_executor(),
                    "open_folder_by_id",
                    json!({"folderId":id}),
                )
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                match result {
                    Ok(folder) => {
                        if !s.projects.iter().any(|p| p.id == folder.id) {
                            s.projects.push(folder.clone());
                        }
                        let existing = s
                            .tabs
                            .contexts
                            .iter()
                            .find(|(_, (p, _))| p.id == folder.id)
                            .map(|(id, _)| *id);
                        if let Some(chat) = existing {
                            s.switch_tab(Some(chat), w, cx);
                        } else {
                            s.select_project(folder, w, cx);
                        }
                        super::refresh_recent(cx);
                    }
                    Err(error) => {
                        eprintln!("打开托盘最近项目失败，id={id}：{error}");
                        s.status = error;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
