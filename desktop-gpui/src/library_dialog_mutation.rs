use super::*;
impl FileDialog {
    pub(super) fn can_submit(&self, cx: &App) -> bool {
        if self.busy {
            return false;
        }
        if self.action == "切片管理" {
            return !self.content.read(cx).value().trim().is_empty()
                && self.content.read(cx).value().chars().count() <= CONTENT_LIMIT
                && self.name.read(cx).value().chars().count() <= TITLE_LIMIT
                && self.question.read(cx).value().chars().count() <= QUESTION_LIMIT;
        }
        match self.action {
            CREATE_FOLDER => {
                let name = self.name.read(cx).value();
                !name.trim().is_empty() && name.chars().count() <= FOLDER_NAME_LIMIT
                    && !name.chars().any(char::is_control)
            }
            "重命名" => {
                let name = self.name.read(cx).value();
                !name.trim().is_empty() && name.trim() != field(&self.file, "fileName")
                    && name.chars().count() <= NAME_LIMIT
            }
            "移动到" => self.destination != field(&self.file, "folderId")
                && self.folders.iter().any(|(id, _)| id == &self.destination),
            _ => true,
        }
    }
    pub(super) fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_submit(cx) {
            return;
        }
        let mut input = self.input();
        let cmd = match self.action {
            CREATE_FOLDER => {
                input = json!({"scope":self.scope, "category":self.category,
                    "parentId":self.destination, "folderName":self.name.read(cx).value().trim()});
                "knowledge_library_folder_create"
            }
            "重命名" => {
                let name = self.name.read(cx).value().trim().to_owned();
                if name == field(&self.file, "fileName") {
                    self.dismiss(w, cx);
                    return;
                }
                input["fileName"] = json!(name);
                "knowledge_library_file_update"
            }
            "移动到" => {
                if self.destination.is_empty() || self.destination == field(&self.file, "folderId")
                {
                    self.dismiss(w, cx);
                    return;
                }
                if !self.folders.iter().any(|(id, _)| id == &self.destination) {
                    return;
                }
                input["folderId"] = json!(self.destination);
                "knowledge_library_file_update"
            }
            "删除" => "knowledge_library_file_delete",
            "切片管理" => self.point_command(&mut input, cx),
            _ => return,
        };
        self.perform((cmd, input), w, cx);
    }
    pub(super) fn perform(
        &mut self,
        (cmd, input): (&'static str, Value),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error.clear();
        let api = self.api.clone();
        eprintln!("知识库操作开始，command={cmd}");
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(cmd, json!({"input":input})) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(_) if cmd.contains("_point_") => {
                        s.point = None;
                        s.load_points(cx);
                    }
                    Ok(value) => s.finish_change(value, w, cx),
                    Err(error) => {
                        eprintln!("知识库操作失败，command={cmd}，error={error}");
                        s.error = error;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn finish_change(&mut self, value: Value, w: &mut Window, cx: &mut Context<Self>) {
        let folder = field(&value, "folderId");
        if self.action == CREATE_FOLDER && folder.is_empty() {
            self.error = "未收到新文件夹编号，请刷新目录后确认。".into();
            return;
        }
        let _ = self.owner.update(cx, |library, cx| {
            if library.category != self.category || !library.tree.as_ref().is_some_and(|t| t.scope == self.scope) {
                return;
            }
            if self.action == CREATE_FOLDER {
                library.created_folder(folder.to_owned(), w, cx);
            } else {
                library.load_tree(cx);
            }
        });
        self.dismiss(w, cx);
    }
}
