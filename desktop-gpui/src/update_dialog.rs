use crate::workspace::Workspace;
use gpui_kit::{component::text::TextViewState, *};
use std::rc::Rc;
#[path = "update_download.rs"]
mod download;
#[path = "update_release.rs"]
mod release;
#[path = "update_dialog_view.rs"]
mod view;
use release::Release;

pub(crate) struct UpdateCheck {
    result: Option<Result<Option<Release>, String>>,
    fetching: bool,
    downloading: bool,
    downloaded: (u64, u64),
    installer: Option<download::Installer>,
    error: Option<String>,
    notes: Option<Entity<TextViewState>>,
    scale: Rc<std::cell::Cell<f32>>,
}
impl UpdateCheck {
    pub(crate) fn available(&self) -> Option<&str> {
        self.result
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .and_then(|r| r.as_ref())
            .map(|r| r.version.as_str())
    }
    pub(crate) fn checking(&self) -> bool {
        self.fetching || self.downloading
    }
    fn query(&mut self, cx: &mut Context<Self>) {
        if self.checking() {
            return;
        }
        self.fetching = true;
        self.result = None;
        self.error = None;
        self.installer = None;
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async { release::check() })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.fetching = false;
                s.notes = result.as_ref().ok().and_then(|r| r.as_ref()).map(|r| {
                    cx.new(|cx| {
                        TextViewState::markdown(
                            if r.notes.is_empty() {
                                "暂无更新说明"
                            } else {
                                &r.notes
                            },
                            cx,
                        )
                    })
                });
                if let Err(error) = &result {
                    eprintln!("应用更新检查失败：{error}");
                }
                s.result = Some(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn download(&mut self, cx: &mut Context<Self>) {
        if self.checking() {
            return;
        }
        let Some(Ok(Some(release))) = &self.result else {
            return;
        };
        let release = release.clone();
        self.downloading = true;
        self.error = None;
        self.downloaded = (0, release.installer().map_or(0, |a| a.size));
        let (sender, receiver) = async_channel::unbounded();
        cx.spawn(async move |view, cx| {
            while let Ok(progress) = receiver.recv().await {
                if view
                    .update(cx, |s, cx| {
                        s.downloaded = progress;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    download::prepare(&release, |bytes, total| {
                        let _ = sender.try_send((bytes, total));
                    })
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.downloading = false;
                match result {
                    Ok(installer) => s.installer = Some(installer),
                    Err(error) => {
                        eprintln!("应用更新下载或校验失败：{error}");
                        s.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
impl Workspace {
    pub(crate) fn init_update_check(&mut self, cx: &mut Context<Self>) {
        let panel = cx.new(|_| UpdateCheck {
            result: None,
            fetching: false,
            downloading: false,
            downloaded: (0, 0),
            installer: None,
            error: None,
            notes: None,
            scale: Rc::new(std::cell::Cell::new(1.)),
        });
        cx.observe(&panel, |_, _, cx| cx.notify()).detach();
        self.update_check = Some(panel);
    }
    pub fn check_update_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count > 0 {
            return;
        }
        let Some(panel) = self.update_check.clone() else {
            return;
        };
        panel.update(cx, |s, cx| {
            if s.result.is_none() || matches!(s.result, Some(Err(_))) {
                s.query(cx);
            }
        });
        let body = panel.clone();
        let modal = self.open_native_dialog(
            (
                crate::motion::DialogLayout::Update,
                "软件更新",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        );
        let scale = modal.read(cx).scale.clone();
        panel.update(cx, |s, _| s.scale = scale);
    }
}
