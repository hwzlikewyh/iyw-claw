use super::*;
use gpui_kit::assets::IconName;

#[derive(Default)]
pub(super) struct Setting {
    enabled: bool,
    busy: bool,
    failed: bool,
}

fn label(key: &str) -> &'static str {
    crate::native_language::active_catalog()["GeneralSettings"][key]
        .as_str()
        .unwrap_or_default()
}

pub(super) fn available() -> bool {
    cfg!(windows)
        && crate::service::local::current().is_some()
        && iyw_claw_lib::brand::policy::visible("updates")
}

fn update_hint() -> &'static str {
    if crate::update_dialog::managed_install() {
        return label("silentAutoUpdateHint");
    }
    if crate::native_language::english() {
        "This preference is saved here. Automatic installation requires the managed desktop app and a compatible installer. Check for updates in the title bar."
    } else {
        "偏好会保存在此工作区。自动安装需要受管桌面版和兼容的安装向导。当前可从标题栏手动检查更新。"
    }
}

impl General {
    pub(super) fn update_preference(&mut self, enabled: Option<bool>, cx: &mut Context<Self>) {
        use crate::update_dialog::release;
        if self.update.busy || !available() {
            return;
        }
        self.update.busy = true;
        self.update.failed = false;
        let job = cx.background_executor().spawn(async move {
            match enabled {
                Some(value) => release::set_silent(value),
                None => release::read_preference(),
            }
        });
        let owner = self.owner.clone();
        cx.spawn(async move |page, cx| {
            let result = job.await;
            if let Ok(prefs) = &result {
                let _ = owner.update(cx, |s, cx| {
                    if let Some(panel) = &s.update_check {
                        panel.update(cx, |s, cx| s.sync_preferences(prefs.clone(), cx));
                    }
                });
            }
            let _ = page.update(cx, |s, cx| {
                s.update.busy = false;
                match result {
                    Ok(prefs) => s.update.enabled = prefs.silent_auto_update,
                    Err(_) => s.update.failed = true,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn update_section(&self, cx: &Context<Self>) -> Div {
        let toggle = Switch::new("gpui-silent-update")
            .accessibility_label(label("silentAutoUpdateLabel"))
            .checked(self.update.enabled)
            .disabled(self.update.busy || self.update.failed)
            .on_click(cx.listener(|s, value, _, cx| s.update_preference(Some(*value), cx)));
        let mut body = v_flex().child(form::row(
            label("silentAutoUpdateLabel"),
            update_hint(),
            toggle,
            cx,
        ));
        if self.update.failed {
            let retry = Button::new("retry-update-pref")
                .ghost()
                .small()
                .label(label("silentAutoUpdateRetry"))
                .on_click(cx.listener(|s, _, _, cx| s.update_preference(None, cx)));
            let reason = if crate::native_language::english() {
                "Check the application data directory."
            } else {
                "请检查应用数据目录是否可用。"
            };
            let error = label("silentAutoUpdateFailed").replace("{message}", reason);
            body = body.child(
                h_flex()
                    .px_4()
                    .py_2()
                    .gap_2()
                    .text_xs()
                    .text_color(Colors::get(cx).danger())
                    .child(error)
                    .child(retry),
            );
        }
        form::section_icon(
            (label("appUpdateTitle"), "", Some(IconName::RefreshCw)),
            body,
            cx,
        )
    }
}
