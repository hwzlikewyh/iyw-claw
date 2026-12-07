use super::{form, *};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        menu::{DropdownMenu, PopupMenuItem},
        switch::Switch,
        Disableable,
    },
};
use serde_json::{json, Value};
#[path = "settings_backup.rs"]
mod backup;
#[path = "settings_log_report.rs"]
mod report;
#[path = "settings_system_view.rs"]
mod view;
use view::label;
pub(super) struct System {
    api: Service,
    proxy: Entity<InputState>,
    settings: Value,
    language: Value,
    loading: bool,
    saving: bool,
    error: Option<String>,
    backup: Entity<backup::Backup>,
    report: Entity<report::Report>,
}
impl System {
    pub(super) fn new((api,workspace): (Service,WeakEntity<Workspace>), w: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut s = Self {
            proxy: cx.new(|cx| InputState::new(w, cx).placeholder("http://127.0.0.1:7890")),
            settings: Value::Null,
            language: Value::Null,
            loading: false,
            saving: false,
            error: None,
            backup: cx.new(|cx| backup::Backup::new((api.clone(),workspace), w, cx)),
            report: cx.new(|cx| report::Report::new(api.clone(), w, cx)),
            api,
        };
        cx.subscribe_in(&s.proxy, w, |s, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Blur) {
                s.save_proxy(s.settings["enabled"] == true, cx);
            }
        })
        .detach();
        s.load(w, cx);
        s
    }
    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.loading = true;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let proxy = api.call::<Value>("get_system_proxy_settings", json!({}))?;
                    let language = api.call::<Value>("get_system_language_settings", json!({}))?;
                    Ok::<_, String>((proxy, language))
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.loading = false;
                match result {
                    Ok((settings, language)) => {
                        s.proxy.update(cx, |input, cx| {
                            input.set_value(
                                settings["proxy_url"].as_str().unwrap_or_default(),
                                w,
                                cx,
                            )
                        });
                        s.settings = settings;
                        s.language = language;
                        s.error = None;
                    }
                    Err(error) => s.error = Some(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn save(&mut self, (command, value): (&'static str, Value), cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.saving = true;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, json!({"settings":value})) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.saving = false;
                match result {
                    Ok(value) => {
                        if command == "update_system_proxy_settings" {
                            s.settings = value;
                        } else {
                            crate::native_language::apply(&value,cx);
                            s.language = value;
                        }
                        s.error = None;
                    }
                    Err(error) => {
                        eprintln!("保存系统设置失败，command={command}：{error}");
                        s.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn save_proxy(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let url = self.proxy.read(cx).value().trim().to_owned();
        if enabled && url.is_empty() {
            self.error = Some("启用代理前请填写代理地址".into());
            cx.notify();
            return;
        }
        if self.settings["enabled"] == enabled
            && self.settings["proxy_url"].as_str().unwrap_or_default() == url
        {
            return;
        }
        self.save(
            (
                "update_system_proxy_settings",
                json!({"enabled":enabled,"proxy_url":if url.is_empty(){None}else{Some(url)}}),
            ),
            cx,
        );
    }
}
