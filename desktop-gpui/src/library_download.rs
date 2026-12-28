use super::*;
use std::path::{Path, PathBuf};

impl Library {
    pub(super) fn download(&mut self, file: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = &self.tree else { return };
        let id = field(file, "fileId").to_owned();
        if !self.downloads.insert(id.clone()) {
            return;
        }
        let name = suggested_name(field(file, "fileName"), field(file, "fileExt"));
        let directory = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_default();
        let choose = cx.prompt_for_new_path(&directory, Some(&name));
        let input = json!({
            "scope": tree.scope, "fileUrl": field(file, "fileUrl"), "tosUrl": field(file, "tosUrl"),
            "fileSize": file["fileSize"].as_u64().unwrap_or_default(),
        });
        let api = self.api.clone();
        cx.spawn_in(window, async move |view, cx| {
            let result = match choose.await {
                Ok(Ok(Some(path))) => {
                    let _ = view.update_in(cx, |_, w, cx| {
                        w.push_notification(Notification::info(format!("正在下载 {name}…")), cx);
                    });
                    cx.background_executor()
                        .spawn(async move { save(&api, input, path).map(|_| true) })
                        .await
                }
                Ok(Ok(None)) => Ok(false),
                _ => Err("无法打开保存对话框".into()),
            };
            let _ = view.update_in(cx, |s, w, cx| {
                s.downloads.remove(&id);
                let notice = match result {
                    Ok(true) => Notification::success(format!("已保存 {name}")),
                    Ok(false) => return,
                    Err(error) => Notification::error(format!("下载失败，{error}")),
                };
                w.push_notification(notice, cx);
            });
        }).detach();
    }
}

fn suggested_name(name: &str, extension: &str) -> String {
    let mut name = name.replace(|c: char| c.is_control() || "<>:\"/\\|?*".contains(c), "_")
        .trim().trim_end_matches(['.', ' ']).to_owned();
    let stem = name.split('.').next().unwrap_or_default().to_ascii_lowercase();
    if matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || ["lpt", "com"].iter().any(|prefix| stem.strip_prefix(prefix).is_some_and(|n| {
            n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9')
        }))
    {
        name.insert(0, '_');
    }
    if name.is_empty() {
        name = "file".into();
    }
    let ext = extension.trim().trim_start_matches('.');
    if !ext.is_empty() && ext.bytes().all(|c| c.is_ascii_alphanumeric())
        && !Path::new(&name).extension().is_some_and(|value| value.eq_ignore_ascii_case(ext))
    {
        name.push('.');
        name.push_str(ext);
    }
    name
}

fn save(api: &Service, input: Value, path: PathBuf) -> Result<(), String> {
    use iyw_claw_lib::commands::knowledge::{download, library};
    if !path.is_absolute() || path.file_name().is_none() {
        return Err("保存位置无效".into());
    }
    let Some(host) = crate::service::local::current() else {
        return api.download_library_file(input, &path);
    };
    let input: download::Download = serde_json::from_value(input).map_err(|_| "文件信息不完整")?;
    let state = host.state.clone();
    let wait = ("knowledge_library_download", Duration::from_secs(3600));
    crate::service::local::invoke(&host, wait, async move {
        library::require_scope(&state.db.conn, &input.scope).await.map_err(|e| e.to_string())?;
        let temporary = download::stage(&input, &path).await.map_err(|e| e.to_string())?;
        library::require_scope(&state.db.conn, &input.scope).await.map_err(|e| e.to_string())?;
        temporary.persist(path).map_err(|error| error.error.to_string())?;
        Ok(())
    })
}
