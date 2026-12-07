use super::*;
use crate::{native_dialog::NativeDialog, service::Service};
use gpui_kit::{
    assets::IconName,
    component::menu::{PopupMenu, PopupMenuItem},
};
use std::path::PathBuf;
#[path = "artifact_operation_channels.rs"]
mod channels;
#[cfg(windows)]
#[path = "artifact_file_clipboard.rs"]
mod file_clipboard;
#[path = "artifact_operation_menu.rs"]
mod menu;
#[path = "artifact_operation_save.rs"]
mod save;

pub(crate) struct ArtifactOperations {
    api: Service,
    owner: WeakEntity<Workspace>,
    modal: Option<WeakEntity<NativeDialog>>,
    busy: bool,
    notice: Option<String>,
    error: bool,
    channels: Option<Vec<channels::Target>>,
    channel_error: bool,
    channel_task: Option<Task<()>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Workspace,
    Attach,
    Save,
    CopyFile,
    CopyName,
    CopyPath,
    Open,
    OpenWith,
    Reveal,
}

impl ArtifactOperations {
    pub(crate) fn new(api: Service, owner: WeakEntity<Workspace>, cx: &mut Context<Self>) -> Self {
        let mut state = Self {
            api,
            owner,
            modal: None,
            busy: false,
            notice: None,
            error: false,
            channels: None,
            channel_error: false,
            channel_task: None,
        };
        state.load_channels(cx);
        state
    }

    pub(crate) fn set_modal(&mut self, modal: WeakEntity<NativeDialog>) {
        self.modal = Some(modal);
    }

    pub(crate) fn busy(&self) -> bool {
        self.busy
    }

    pub(crate) fn clear_feedback(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        self.error = false;
        cx.notify();
    }

    pub(crate) fn feedback(&self, cx: &App) -> Option<Div> {
        self.notice.as_ref().map(|message| {
            div()
                .px_3()
                .py_2()
                .text_xs()
                .text_color(if self.error {
                    Colors::get(cx).danger()
                } else {
                    Colors::get(cx).muted_fg
                })
                .child(text(message.clone()))
        })
    }

    fn report(&mut self, result: Result<&str, String>, cx: &mut Context<Self>) {
        self.error = result.is_err();
        self.notice = Some(match result {
            Ok(message) => message.to_owned(),
            Err(error) => {
                eprintln!("成果操作失败：{error}");
                error
            }
        });
        cx.notify();
    }

    fn dispatch(&mut self, (action, item): (Operation, Artifact), w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if action == Operation::Attach && (item.kind == "url" || !std::path::Path::new(&item.path).exists())
        {
            self.report(Err("该成果不能作为文件附件发送".into()), cx);
            return;
        }
        match action {
            Operation::Save => self.save(item, w, cx),
            Operation::Workspace | Operation::Attach => self.return_to_workspace((action, item), w, cx),
            Operation::CopyFile => self.copy_file(item, w, cx),
            Operation::OpenWith => self.open_with(item, cx),
            Operation::CopyName | Operation::CopyPath => {
                let value = if matches!(action, Operation::CopyName) {
                    file_name(&item)
                } else {
                    item.path
                };
                cx.write_to_clipboard(ClipboardItem::new_string(value));
                self.report(Ok("已复制"), cx);
            }
            Operation::Open if item.kind == "url" => {
                if url::Url::parse(&item.path).is_ok_and(|u| matches!(u.scheme(), "https" | "http")) {
                    cx.open_url(&item.path);
                } else {
                    self.report(Err("链接地址无效".into()), cx);
                }
            }
            Operation::Open => {
                if std::path::Path::new(&item.path).exists() {
                    cx.open_with_system(std::path::Path::new(&item.path));
                } else {
                    self.report(Err("文件已不存在".into()), cx);
                }
            }
            Operation::Reveal => {
                if std::path::Path::new(&item.path).exists() {
                    cx.reveal_path(std::path::Path::new(&item.path));
                } else {
                    self.report(Err("文件已不存在".into()), cx);
                }
            }
        }
    }

    fn return_to_workspace(
        &mut self,
        (action, item): (Operation, Artifact),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let state = owner.read(cx);
        if state.pending || state.busy || state.uploading {
            self.report(Err("当前会话正在提交，请稍后重试".into()), cx);
            return;
        }
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
        w.defer(cx, move |w, cx| {
            owner.update(cx, |s, cx| {
                s.page_request.take();
                s.page_view.take();
                if matches!(action, Operation::Attach) {
                    let file = crate::attachment::Attachment {
                        id: uuid::Uuid::new_v4().to_string(),
                        name: file_name(&item),
                        source: item.path.clone(),
                        path: item.path,
                        directory: item.kind == "directory",
                        image: false,
                    };
                    s.insert_attachment(&file, w, cx);
                } else {
                    s.open_artifact_in_workspace(item.path, w, cx);
                }
                cx.notify();
            })
        });
    }

    fn copy_file(&mut self, item: Artifact, w: &Window, cx: &mut Context<Self>) {
        #[cfg(windows)]
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let hwnd = match HasWindowHandle::window_handle(w).map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
                _ => return,
            };
            self.busy = true;
            cx.spawn(async move |view, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        file_clipboard::copy_file(std::path::Path::new(&item.path), hwnd)
                            .map_err(|e| e.to_string())
                    })
                    .await;
                let _ = view.update(cx, |s, cx| {
                    s.busy = false;
                    s.report(result.map(|_| "已复制文件"), cx);
                });
            })
            .detach();
            cx.notify();
        }
        #[cfg(not(windows))]
        {
            let _ = (item, w, cx);
        }
    }

    fn open_with(&mut self, item: Artifact, cx: &mut Context<Self>) {
        #[cfg(windows)]
        {
            let result = std::process::Command::new("rundll32.exe")
                .arg("shell32.dll,OpenAs_RunDLL")
                .arg(item.path)
                .spawn()
                .map(|_| "请选择打开方式")
                .map_err(|e| e.to_string());
            self.report(result, cx);
        }
        #[cfg(not(windows))]
        {
            let _ = (item, cx);
        }
    }
}

fn file_name(item: &Artifact) -> String {
    if item.kind == "url" {
        return item.display_name.clone();
    }
    std::path::Path::new(&item.path)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| item.display_name.clone())
}

pub(super) fn image_artifact(item: &Artifact) -> bool {
    let parsed = url::Url::parse(&item.path).ok();
    let path = parsed
        .as_ref()
        .filter(|_| item.kind == "url")
        .map(|u| u.path())
        .unwrap_or(&item.path);
    let ext = std::path::Path::new(path)
        .extension()
        .or_else(|| std::path::Path::new(&item.display_name).extension())
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "avif"
    )
}
