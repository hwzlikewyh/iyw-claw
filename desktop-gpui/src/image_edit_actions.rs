use super::*;

impl ImageViewer {
    pub(crate) fn render_edited(&mut self, cx: &mut Context<Self>) {
        let picture = self.picture.clone();
        let input = (self.editor.state.clone(), self.editor.size, self.rotation);
        let renderer = cx.svg_renderer().clone();
        self.rotating = Some(cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { export::render(&picture, input, renderer) })
                .await;
            let _ = view.update(cx, |v, cx| {
                v.rotating = None;
                match result {
                    Ok(image) => {
                        cx.drop_image(v.displayed.clone(), None);
                        v.displayed = image.render;
                    }
                    Err(error) => v.error = Some(format!("图片编辑渲染失败：{error}")),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn export_edit(&mut self, send: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.finish_text(w, cx);
        if self.saving || self.rotating.is_some() || !self.gallery.ready() {
            return;
        }
        let scope = self.attach_scope(cx);
        if send && scope.is_none() {
            self.error = Some("对话窗口已关闭".into());
            cx.notify();
            return;
        }
        let picture = self.picture.clone();
        let input = (self.editor.state.clone(), self.editor.size, self.rotation);
        let modified = self.editor.modified() || self.rotation != 0;
        let renderer = cx.svg_renderer().clone();
        let title = self.title.clone();
        let api = self.gallery.host.api.clone();
        self.saving = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let output = if modified {
                        export::render(&picture, input, renderer)?
                    } else {
                        picture
                    };
                    let name = edited_name(&title, modified);
                    if send {
                        let api = api.ok_or("本地服务尚未连接")?;
                        let (epoch, context) = scope.ok_or("对话窗口已关闭")?;
                        Ok(EditOutput::Attachment(
                            epoch,
                            prepare(&api, output, &name, &context)?,
                        ))
                    } else {
                        Ok(EditOutput::Download(output, name))
                    }
                })
                .await;
            let _ = view.update_in(cx, |v, w, cx| v.accept_export(result, w, cx));
        })
        .detach();
    }

    fn attach_scope(&self, cx: &App) -> Option<(u64, serde_json::Value)> {
        let destination = self.gallery.host.workspace.upgrade();
        destination.as_ref().map(|v| {
            let workspace = v.read(cx);
            let selected = workspace.selector_scope();
            let choice = workspace.selector_selection();
            (
                workspace.epoch,
                serde_json::json!({"sessionId":selected.1.map(|id|format!("conversation-{id}")),
                "resourceContext":{"agentType":selected.0,"modelId":choice.values.get("model")}}),
            )
        })
    }

    fn accept_export(
        &mut self,
        result: Result<EditOutput, String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = false;
        match result {
            Ok(EditOutput::Download(picture, name)) => {
                self.saving = true;
                let view = cx.weak_entity();
                crate::message_image::save::save(
                    (picture, name, 0),
                    move |error, cx| {
                        let _ = view.update(cx, |v, cx| {
                            v.saving = false;
                            v.error = error;
                            cx.notify();
                        });
                    },
                    cx,
                );
            }
            Ok(EditOutput::Attachment(epoch, (file, payload))) => {
                let modal = self.modal.clone();
                let accepted = self
                    .gallery
                    .host
                    .workspace
                    .update(cx, |workspace, cx| {
                        if workspace.epoch != epoch {
                            return false;
                        }
                        if let Some(payload) = payload {
                            workspace.attachments.insert(file.id.clone(), payload);
                        }
                        workspace.insert_attachment(&file, w, cx);
                        if let Some(modal) = &modal {
                            let focus = workspace.draft.read(cx).focus_handle(cx);
                            let _ = modal.update(cx, |dialog, _| dialog.return_focus_to(focus));
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if accepted {
                    self.close(w, cx);
                } else {
                    self.error = Some("对话已切换，请在目标对话重新添加图片".into());
                }
            }
            Err(error) => self.error = Some(format!("图片编辑操作失败：{error}")),
        }
        cx.notify();
    }
}

type AttachmentResult = (
    crate::attachment::Attachment,
    Option<Arc<serde_json::Value>>,
);
enum EditOutput {
    Download(LoadedPicture, String),
    Attachment(u64, AttachmentResult),
}

fn edited_name(name: &str, modified: bool) -> String {
    if !modified {
        return name.to_owned();
    }
    let base = std::path::Path::new(name)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    format!("{base}-annotated.png")
}

fn prepare(
    api: &crate::service::Service,
    image: LoadedPicture,
    name: &str,
    context: &serde_json::Value,
) -> Result<AttachmentResult, String> {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("iyw-edit-{}.png", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        file.write_all(&image.original.bytes)
            .map_err(|e| e.to_string())?;
        drop(file);
        let (mut attachment, payload) = crate::attachment::prepare(api, path.clone(), context)?;
        if let Some(local) = payload.as_ref().and_then(|p| p["local_path"].as_str()) {
            attachment.path = local.into();
            attachment.source = local.into();
        }
        attachment.name = name.into();
        Ok((attachment, payload))
    })();
    if let Err(error) = std::fs::remove_file(&path) {
        if error.kind() != std::io::ErrorKind::NotFound {
            eprintln!("图片编辑临时文件清理失败：{error}");
        }
    }
    result
}
