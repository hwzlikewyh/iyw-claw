use super::*;
use gpui_kit::component::{notification::Notification, WindowExt};
#[path = "library_dialog.rs"]
pub(super) mod dialog;
#[path = "library_download.rs"]
mod download;
#[path = "library_file_menu.rs"]
mod menu;
#[path = "library_preview.rs"]
mod preview;
pub(crate) use preview::case_preview;

impl Library {
    pub(super) fn choose(
        &mut self,
        action: &'static str,
        file: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        match action {
            "查看文档" => preview::open(self, file, w, cx),
            "设计·解析" => {
                let query = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("agent_id", "1")
                    .append_pair("category", &self.category.to_string())
                    .append_pair("file_id", field(&file, "fileId"))
                    .append_pair("file_name", field(&file, "fileName"))
                    .finish();
                cx.open_url(&format!("https://ai.iyw.cn/#/agent_new?{query}"));
            }
            "下载" => self.download(&file, w, cx),
            "刷新状态" => self.refresh_file(file, w, cx),
            _ => dialog::open(self, (action, file), w, cx),
        }
    }
    fn refresh_file(&mut self, file: Value, w: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = &self.tree else { return };
        let (scope, category, api) = (tree.scope.clone(), self.category, self.api.clone());
        let input = json!({"scope":scope,"category":category,"fileIds":[file["fileId"]],"forceRefresh":true});
        self.busy = true;
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>("knowledge_library_refresh", json!({"input":input}))
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(data)
                        if s.category == category
                            && s.tree.as_ref().is_some_and(|t| t.scope == scope) =>
                    {
                        let matched = data["list"].as_array().is_some_and(|items| {
                            items.iter().any(|item| item["fileId"] == file["fileId"])
                        });
                        let feedback = if matched {
                            Notification::success("文件状态已刷新")
                        } else {
                            Notification::error("解析状态暂时无法更新，可稍后手动刷新。")
                        };
                        w.push_notification(feedback, cx);
                        s.load_tree(cx);
                    }
                    Ok(_) => {}
                    Err(error) => {
                        eprintln!("刷新知识库文件状态失败：{error}");
                        w.push_notification(Notification::error(error), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
