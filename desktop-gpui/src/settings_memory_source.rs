use super::*;
impl Memory {
    pub(super) fn open_source(
        &mut self,
        conversation: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = conversation["id"]
            .as_i64()
            .and_then(|id| i32::try_from(id).ok())
        else {
            return;
        };
        let (api, workspace, main) = (self.api.clone(), self.workspace.clone(), self.main);
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let page = api.history(id, (None, false))?;
                    let conversation: crate::service::Conversation =
                        serde_json::from_value(page["summary"].clone())
                            .map_err(|e| e.to_string())?;
                    let folder = api.call::<crate::service::Project>(
                        "get_folder",
                        json!({"folderId":conversation.folder_id}),
                    )?;
                    Ok::<_, String>((folder, conversation))
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| match result {
                Ok((folder, conversation)) => {
                    w.close_dialog(cx);
                    let _ = main.update(cx, |_, w, cx| {
                        let _ = workspace.update(cx, |s, cx| {
                            s.show_sidebar_session(folder, conversation, w, cx)
                        });
                        w.activate_window();
                    });
                }
                Err(error) => {
                    s.error = Some(error);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
