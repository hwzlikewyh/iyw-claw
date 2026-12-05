use super::*;
use crate::{motion::DialogLayout, native_dialog::NativeDialog};
use std::{
    collections::VecDeque,
    path::PathBuf,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
#[path = "library_upload_transfer.rs"]
mod transfer;
#[path = "library_upload_view.rs"]
mod view;
const MAX_FILES: usize = 10;
const CONCURRENCY: usize = 2;

#[derive(Clone)]
struct UploadFile {
    id: String,
    path: PathBuf,
    size: u64,
    modified: Option<std::time::SystemTime>,
    phase: String,
    progress: u64,
    error: String,
    cancel: Arc<AtomicBool>,
}
struct UploadDialog {
    api: Service,
    executor: BackgroundExecutor,
    target: Value,
    owner: WeakEntity<Library>,
    modal: Option<WeakEntity<NativeDialog>>,
    rows: Vec<UploadFile>,
    pending: VecDeque<String>,
    running: usize,
    validating: bool,
    limits: bool,
    error: String,
}
impl Drop for UploadDialog {
    fn drop(&mut self) {
        for row in &self.rows {
            row.cancel.store(true, Ordering::Release);
        }
        let api = self.api.clone();
        let scope = self.target["scope"].clone();
        let ids = self.rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        self.executor
            .spawn(async move {
                for id in ids {
                    let _ = api.call::<Value>(
                        "knowledge_upload_abort",
                        json!({"input":{"scope":scope,"uploadId":id}}),
                    );
                }
            })
            .detach();
    }
}
impl Library {
    pub(super) fn pick_uploads(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(tree), Some(owner)) = (&self.tree, self.owner.upgrade()) else {
            return;
        };
        let target = json!({"scope":tree.scope,"category":self.category,"folderId":self.folder,"folderName":self.folder_path()});
        let page = cx.weak_entity();
        let executor = cx.background_executor().clone();
        let view = cx.new(|_| UploadDialog {
            api: self.api.clone(),
            executor,
            target,
            owner: page,
            modal: None,
            rows: vec![],
            pending: VecDeque::new(),
            running: 0,
            validating: false,
            limits: false,
            error: String::new(),
        });
        let body = view.clone();
        let modal = owner.update(cx, |s, cx| {
            s.open_native_dialog(
                (
                    DialogLayout::LibraryUpload,
                    "上传资料",
                    Rc::new(move |_, _| body.clone().into_any_element()),
                    Rc::new(|_| true),
                ),
                w,
                cx,
            )
        });
        view.update(cx, |s, _| s.modal = Some(modal.downgrade()));
    }
}
impl UploadDialog {
    fn pick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.running > 0 || self.validating {
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("选择文件".into()),
        });
        cx.spawn_in(w, async move |view, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                let _ = view.update(cx, |s, cx| s.add(paths, cx));
            }
        })
        .detach();
    }
    fn add(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.running > 0 || self.validating {
            return;
        }
        self.validating = true;
        self.error.clear();
        cx.spawn(async move |view, cx| {
            let rows = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .into_iter()
                        .map(transfer::validate)
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.validating = false;
                for row in rows {
                    if s.rows.iter().any(|r| {
                        r.path == row.path && r.size == row.size && r.modified == row.modified
                    }) {
                        continue;
                    }
                    if s.rows.len() == MAX_FILES {
                        s.error = "每批最多上传 10 个文件".into();
                        break;
                    }
                    s.rows.push(row);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn start(&mut self, cx: &mut Context<Self>) {
        if self.running > 0 || self.validating {
            return;
        }
        self.error.clear();
        self.pending = self
            .rows
            .iter()
            .filter(|r| matches!(r.phase.as_str(), "ready" | "failed"))
            .map(|r| r.id.clone())
            .collect();
        self.launch_next(cx);
    }
    fn launch_next(&mut self, cx: &mut Context<Self>) {
        while self.running < CONCURRENCY {
            let Some(id) = self.pending.pop_front() else {
                break;
            };
            let Some(row) = self
                .rows
                .iter_mut()
                .find(|r| r.id == id && r.phase != "cancelled")
            else {
                continue;
            };
            row.cancel.store(false, Ordering::Release);
            row.phase = "receiving".into();
            row.error.clear();
            let (api, target, file) = (self.api.clone(), self.target.clone(), row.clone());
            self.running += 1;
            let (send, recv) = async_channel::unbounded();
            let worker = cx
                .background_executor()
                .spawn(async move { transfer::run(&api, &target, (&file, send)) });
            cx.spawn(async move |view, cx| {
                while let Ok(status) = recv.recv().await {
                    let _ = view.update(cx, |s, cx| s.status(&id, status, cx));
                }
                let result = worker.await;
                let _ = view.update(cx, |s, cx| {
                    s.running = s.running.saturating_sub(1);
                    if let Some(row) = s
                        .rows
                        .iter_mut()
                        .find(|r| r.id == id && r.phase != "cancelled")
                    {
                        match result {
                            Ok(()) => row.phase = "complete".into(),
                            Err(e) => {
                                row.phase = "failed".into();
                                row.error = e;
                            }
                        }
                    }
                    s.refresh_library(cx);
                    s.launch_next(cx);
                    cx.notify();
                });
            })
            .detach();
        }
        if let Some(modal) = &self.modal {
            let _ = modal.update(cx, |m, cx| {
                m.backdrop_closable = self.running == 0;
                cx.notify();
            });
        }
        cx.notify();
    }
    fn status(&mut self, id: &str, value: Value, cx: &mut Context<Self>) {
        if let Some(row) = self
            .rows
            .iter_mut()
            .find(|r| r.id == id && r.phase != "cancelled")
        {
            row.phase = field(&value, "phase").into();
            row.progress = value[if row.phase == "receiving" {
                "receivedBytes"
            } else {
                "sentBytes"
            }]
            .as_u64()
            .unwrap_or(0);
            row.error = field(&value, "error").into();
        }
        cx.notify();
    }
    fn refresh_library(&self, cx: &mut App) {
        let _ = self.owner.update(cx, |s, cx| {
            if s.category as u64 == self.target["category"].as_u64().unwrap_or(2)
                && s.tree
                    .as_ref()
                    .is_some_and(|t| self.target["scope"] == t.scope)
            {
                s.load_tree(cx);
            }
        });
    }
    fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter_mut().find(|r| r.id == id) else {
            return;
        };
        row.cancel.store(true, Ordering::Release);
        let reference = json!({"scope":self.target["scope"],"uploadId":id});
        let api = self.api.clone();
        cx.background_executor()
            .spawn(async move {
                let _ = api.call::<Value>("knowledge_upload_abort", json!({"input":reference}));
            })
            .detach();
        if self.running > 0 {
            row.phase = "cancelled".into();
        } else {
            self.rows.retain(|r| r.id != id);
        }
        cx.notify();
    }
    fn dismiss(&self, w: &mut Window, cx: &mut App) {
        for row in &self.rows {
            row.cancel.store(true, Ordering::Release);
        }
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }
}
