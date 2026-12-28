use crate::preview::{Document, Preview};
use crate::service::Project;
use crate::workspace::Workspace;
use gpui_kit::*;
use serde_json::json;

impl Workspace {
    pub fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.pending {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.close_sidebar_drawer(window, cx);
        let epoch = self.epoch;
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("打开项目".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            let path = match picker.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) => return,
                _ => None,
            };
            if !view.update(cx, |s, _| {
                s.epoch == epoch && !s.busy && !s.pending
            }).unwrap_or(false) {
                return;
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    let path = path.ok_or("未能读取项目路径")?;
                    api.call::<Project>("open_folder", json!({"path":path}))
                })
                .await;
            let _ = view.update_in(cx, |this, window, cx| {
                if this.epoch != epoch { return; }
                match result {
                    Ok(project) => {
                        if !this.projects.iter().any(|p| p.id == project.id) {
                            this.projects.push(project.clone());
                        }
                        this.select_project(project, window, cx);
                    }
                    Err(message) => this.status = message,
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.project.clone();
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("文件预览".into()),
        });
        self.file_task = Some(cx.spawn_in(window, async move |view, cx| {
            let path = match picker.await {
                Ok(Ok(Some(mut paths))) => paths.pop(),
                Ok(Ok(None)) => return,
                _ => None,
            };
            let Some(path) = path else { return };
            if let Some(folder) = project.filter(|p| path.starts_with(&p.path)) {
                let _ = view.update_in(cx, |this, window, cx| {
                    this.open_project_file(&folder, &path.to_string_lossy(), window, cx)
                });
                return;
            }
            let _ = view.update_in(cx, |this, window, cx| {
                this.load_local_preview(path, window, cx);
            });
        }));
    }

    pub fn open_project_file(
        &mut self,
        project: &Project,
        path: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = std::path::Path::new(&project.path);
        let selected = root.join(path);
        let relative = match project_relative(root, &selected) {
            Ok(relative) => relative,
            Err(message) => {
                self.status = message.into();
                cx.notify();
                return;
            }
        };
        let extension = file_extension(relative);
        let text = matches!(extension.as_str(), "md" | "markdown" | "txt" | "csv" | "tsv");
        let native = text || matches!(extension.as_str(), "html" | "htm")
            || cfg!(windows) && matches!(extension.as_str(), "gif" | "pdf");
        if !native {
            let query = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("section", "file")
                .append_pair("folder", &project.id.to_string())
                .append_pair("file", &relative.to_string_lossy())
                .finish();
            let name = relative.file_name().unwrap_or_default().to_string_lossy();
            self.open_page(&name, &format!("/workspace/panel?{query}"), w, cx);
            return;
        }
        self.page_request.take();
        self.page_view.take();
        self.file_task.take();
        #[cfg(windows)]
        if matches!(extension.as_str(), "html" | "htm") {
            let view = Preview::html((selected, Some(root.to_owned())), w, cx);
            return self.mount_preview(view, cx);
        }
        #[cfg(windows)]
        if extension == "gif" {
            let view = Preview::workspace_gif((root.to_owned(), selected), w, cx);
            return self.mount_preview(view, cx);
        }
        if let Some(api) = self.api.clone().filter(|_| text) {
            let view = Preview::project_text((api, root.to_owned(), relative.to_owned()), w, cx);
            return self.mount_preview(view, cx);
        }
        self.load_local_preview(selected, w, cx);
    }

    fn load_local_preview(&mut self, path: std::path::PathBuf, w: &Window, cx: &mut Context<Self>) {
        self.file_task = Some(cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { Document::read(path) })
                .await;
            let _ = view.update_in(cx, |this, w, cx| {
                match result.and_then(|doc| doc.mount(w, cx)) {
                    Ok(p) => this.mount_preview(p, cx),
                    Err(e) => {
                        this.status = e;
                        cx.notify();
                    }
                }
            });
        }));
    }

    fn mount_preview(&mut self, preview: Preview, cx: &mut Context<Self>) {
        if self.dialog_count > 0 {
            preview.visible(false, cx);
        }
        #[cfg(windows)]
        if let Some(doc) = preview.html_document() {
            crate::html_document::HtmlDocument::observe_header(doc,cx);
        }
        self.preview = Some(preview);
        cx.notify();
    }
}

fn project_relative<'a>(
    root: &std::path::Path,
    selected: &'a std::path::Path,
) -> Result<&'a std::path::Path, &'static str> {
    let relative = selected.strip_prefix(root).map_err(|_| "文件不在项目内")?;
    if relative.components().any(|part| !matches!(part, std::path::Component::Normal(_))) {
        return Err("文件路径无效");
    }
    Ok(relative)
}

fn file_extension(relative: &std::path::Path) -> String {
    relative
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
