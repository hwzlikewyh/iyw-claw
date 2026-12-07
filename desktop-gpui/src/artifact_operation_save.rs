use super::*;
impl ArtifactOperations {
    pub(super) fn save(&mut self, item: Artifact, w: &Window, cx: &mut Context<Self>) {
        let name = file_name(&item);
        let directory = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("Downloads");
        let picker = cx.prompt_for_new_path(&directory, Some(&name));
        self.busy = true;
        self.notice = None;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = match picker.await {
                Ok(Ok(Some(destination))) => {
                    cx.background_executor()
                        .spawn(async move { save_file((&api, &item), destination).map(|_| true) })
                        .await
                }
                Ok(Ok(None)) => Ok(false),
                _ => Err("无法打开保存对话框".into()),
            };
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                if !matches!(result, Ok(false)) {
                    s.report(result.map(|_| "已保存"), cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

fn save_file((api, item): (&super::Service, &Artifact), destination: PathBuf) -> Result<(), String> {
    if item.kind != "url" {
        let source = std::fs::canonicalize(&item.path).map_err(|e| e.to_string())?;
        if destination.canonicalize().ok().as_ref() == Some(&source) {
            return Err("保存位置与原文件相同，请选择其他位置".into());
        }
        std::fs::copy(source, destination)
            .map(|_| ())
            .map_err(|e| e.to_string())
    } else {
        let bytes = api.request_bytes("fetch_remote_image", serde_json::json!({"url":item.path}))?;
        std::fs::write(destination, bytes).map_err(|error| error.to_string())
    }
}
