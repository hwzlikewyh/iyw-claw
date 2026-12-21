use crate::{
    service::{Project, Service},
    workspace::Workspace,
};
use gpui_kit::component::{
    input::{InputEvent, InputState},
    v_flex, Icon, IconName,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::json;
use std::path::PathBuf;

pub struct ProjectForm {
    name: Entity<InputState>,
    pub(crate) parent: Option<PathBuf>,
    pending: bool,
    scale: std::rc::Rc<std::cell::Cell<f32>>,
    modal: Option<WeakEntity<crate::native_dialog::NativeDialog>>,
    error: String,
    owner: WeakEntity<Workspace>,
    created: Option<PathBuf>,
}

impl Workspace {
    pub fn new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        let name = cx.new(|cx| InputState::new(window, cx));
        let form = cx.new(|cx| {
            cx.subscribe_in(
                &name,
                window,
                |s: &mut ProjectForm, _, ev: &InputEvent, w, cx| {
                    if matches!(ev, InputEvent::PressEnter { .. }) {
                        s.submit(w, cx);
                    }
                },
            )
            .detach();
            ProjectForm {
                name: name.clone(),
                parent: None,
                pending: false,
                modal: None,
                scale: std::rc::Rc::new(std::cell::Cell::new(1.)),
                error: String::new(),
                owner,
                created: None,
            }
        });
        let content = form.clone();
        let guard = form.downgrade();
        let modal = self.open_native_dialog(
            (
                crate::motion::DialogLayout::Project,
                "新建项目",
                std::rc::Rc::new(move |_, _| content.clone().into_any_element()),
                std::rc::Rc::new(move |cx| guard.upgrade().is_some_and(|s| !s.read(cx).pending)),
            ),
            window,
            cx,
        );
        let scale = modal.read(cx).scale.clone();
        form.update(cx, |s, _| {
            s.modal = Some(modal.downgrade());
            s.scale = scale;
        });
        name.update(cx, |s, cx| s.focus(window, cx));
    }
}

impl ProjectForm {
    fn close(&self, window: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal {
            crate::native_dialog::NativeDialog::dismiss(modal, window, cx);
        }
    }
    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let form = cx.weak_entity();
        let owner = self.owner.clone();
        window.defer(cx, move |window, cx| {
            let _ = owner.update(cx, |s, cx| s.browse_project_parent(form, window, cx));
        });
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let name = self.name.read(cx).value().trim().to_owned();
        let reserved = name
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_uppercase();
        let invalid = name.is_empty()
            || name.starts_with('.')
            || name.ends_with('.')
            || name
                .chars()
                .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
            || matches!(reserved.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|prefix| {
                reserved
                    .strip_prefix(prefix)
                    .is_some_and(|s| s.len() == 1 && "123456789".contains(s))
            });
        if invalid {
            self.error = "请输入有效的项目名，不能包含路径分隔符或系统保留字符。".into();
            cx.notify();
            return;
        }
        let Some(parent) = self.parent.clone() else {
            self.error = "请选择项目所在目录".into();
            cx.notify();
            return;
        };
        let Some(api) = self
            .owner
            .upgrade()
            .and_then(|view| view.read(cx).api.clone())
        else {
            return;
        };
        let path = parent.join(name);
        let reuse = self.created.as_ref() == Some(&path);
        self.pending = true;
        self.error.clear();
        cx.notify();
        cx.spawn_in(window, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { create_project(api, path, reuse) })
                .await;
            let _ = view.update_in(cx, |form, window, cx| {
                form.pending = false;
                match result {
                    Ok(folder) => {
                        form.created = Some(PathBuf::from(&folder.path));
                        let activated = form.owner.update(cx, |this, cx| {
                            if this.busy || this.pending {return false;}
                            if !this.projects.iter().any(|p| p.id == folder.id) {
                                this.projects.push(folder.clone());
                            }
                            this.select_project(folder, window, cx);
                            this.status = "项目已创建并选中".into();
                            true
                        });
                        if activated.unwrap_or(false) { form.close(window,cx); } else {form.error="项目已创建，但未能切换到该项目。请先结束当前草稿的操作或关闭多余会话标签，然后重试。".into();}
                    }
                    Err((created, message)) => {
                        form.created = created;
                        form.error = format!("创建项目失败：{message}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn create_project(
    api: Service,
    path: PathBuf,
    reuse: bool,
) -> Result<Project, (Option<PathBuf>, String)> {
    if !reuse {
        std::fs::create_dir(&path).map_err(|error| {
            (
                None,
                if error.kind() == std::io::ErrorKind::AlreadyExists {
                    "该位置已存在同名文件或目录，请更换名称。".into()
                } else {
                    error.to_string()
                },
            )
        })?;
    }
    api.call("open_folder", json!({"path":path}))
        .map_err(|message| (Some(path), message))
}

impl Render for ProjectForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::dialog_controls as controls;
        let metrics = controls::Metrics::new(self.scale.get(), cx);
        let parent = self
            .parent
            .as_deref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "选择文件夹".into());
        let name = v_flex()
            .gap(metrics.dp(8.))
            .child(controls::text("项目名称"))
            .child(metrics.field(&self.name, "项目名称", self.pending));
        let choose = metrics
            .button("browse", parent, false)
            .relative()
            .w_full()
            .justify_start()
            .pl(metrics.dp(34.))
            .disabled(self.pending)
            .child(
                div()
                    .absolute()
                    .left(metrics.dp(12.))
                    .top(metrics.dp(10.))
                    .child(Icon::new(IconName::FolderOpen).size(metrics.dp(16.))),
            )
            .on_click(cx.listener(|s, _, w, cx| s.browse(w, cx)));
        let path = v_flex()
            .gap(metrics.dp(8.))
            .child(controls::text("项目位置"))
            .child(choose);
        let cancel = metrics
            .button("project-cancel", "取消", false)
            .disabled(self.pending)
            .on_click(cx.listener(|s, _, w, cx| {
                if !s.pending {
                    s.close(w, cx)
                }
            }));
        let create = metrics
            .button(
                "create",
                if self.pending {
                    "正在创建…"
                } else {
                    "创建项目"
                },
                true,
            )
            .disabled(self.pending)
            .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx)));
        metrics
            .surface(
                "新建项目",
                Some("选择存放位置，将在其中创建同名项目文件夹。"),
                cx,
            )
            .child(
                v_flex()
                    .gap(metrics.dp(16.))
                    .child(name)
                    .child(path)
                    .when(!self.error.is_empty(), |s| {
                        s.child(
                            div()
                                .text_color(rgb(0xe7000b))
                                .child(controls::text(self.error.clone())),
                        )
                    })
                    .child(metrics.footer(window).child(cancel).child(create)),
            )
    }
}
