use super::*;
use serde::Deserialize;
#[derive(Deserialize)]
struct Event {
    view: String,
    action: String,
    visible: Option<bool>,
}
impl Settings {
    pub(super) fn open_body(&mut self, w: &Window, cx: &mut Context<Self>) {
        if self.web.is_some() {
            self.navigate_web(cx);
            return;
        }
        if self.web_loading {
            return;
        }
        self.generation += 1;
        self.web_ready = false;
        let view_id = uuid::Uuid::new_v4().to_string();
        self.web_view_id = view_id.clone();
        self.web_section = Some(self.section.key);
        let generation = self.generation;
        let url = format!(
            "{}/settings/{}?nativePane={view_id}",
            self.api.origin, self.section.key
        );
        let builder = match self.api.panel_builder(&url, cx) {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let origin = self.api.origin.clone();
        let owner = cx.weak_entity();
        let context = w.to_async(cx);
        let builder = builder.with_ipc_handler(move |req| {
            if req.body().len() > 512
                || url::Url::parse(&req.uri().to_string())
                    .ok()
                    .is_none_or(|u| u.origin().ascii_serialization() != origin)
            {
                return;
            }
            let Ok(event) = serde_json::from_str::<Event>(req.body()) else {
                return;
            };
            if event.view != view_id {
                return;
            }
            let owner = owner.clone();
            context
                .spawn(async move |cx| {
                    let _ = owner.update_in(cx, |s, w, cx| {
                        if s.generation != generation {
                            return;
                        }
                        if event.action == "ready" {
                            s.web_ready = true;
                            s.navigate_web(cx);
                        } else if event.action == "close" {
                            s.dismiss(w, cx);
                        } else if event.action == "browserVisibility" && s.section.key == "general"
                        {
                            if let Some(visible) = event.visible {
                                s.set_browser_visibility(visible, cx);
                            }
                        }
                    });
                })
                .detach();
        });
        let target = cx.weak_entity();
        self.web_loading = true;
        crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
            let _ = target.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                match result {
                    Ok(web) => {
                        s.web = Some(cx.new(|_| web));
                        s.sync_web_visibility(cx);
                        s.navigate_web(cx);
                    }
                    Err(err) => {
                        eprintln!("设置页面 {} 初始化失败：{err}", s.section.key);
                        s.error = Some(format!("打开设置失败：{err}"));
                    }
                }
                s.web_loading = false;
                cx.notify();
            });
        });
    }
}

impl Settings {
    pub(super) fn web_section_active(&self) -> bool {
        !matches!(
            self.section.key,
            "appearance" | "general" | "agents" | "usage" | "shortcuts" | "system" | "skills" | "user-memory" | "chat-channels" | "quick-messages" | "runtime-environment" | "performance"
        )
    }

    pub(super) fn sync_web_visibility(&self, cx: &mut App) {
        if let Some(web) = &self.web {
            let visible = !self.drawer && self.web_section_active();
            web.update(cx, |web, _| {
                crate::web_mount::memory_target(web, visible);
                if visible {
                    web.show()
                } else {
                    web.hide()
                }
            });
        }
    }

    fn navigate_web(&mut self, cx: &App) {
        if !self.web_ready
            || !self.web_section_active()
            || self.web_section == Some(self.section.key)
        {
            return;
        }
        let Some(web) = &self.web else { return };
        let detail = serde_json::json!({"view":self.web_view_id,"section":self.section.key});
        let result = web.read(cx).raw().evaluate_script(&format!(
            "window.dispatchEvent(new CustomEvent('gpui-settings-navigate',{{detail:{detail}}}))"
        ));
        match result {
            Ok(()) => self.web_section = Some(self.section.key),
            Err(error) => {
                eprintln!("切换设置页面失败，section={}：{error}", self.section.key);
                self.web = None;
                self.web_ready = false;
                self.error = Some(format!("切换设置失败：{error}"));
            }
        }
    }
}

impl Settings {
    fn set_browser_visibility(&self, visible: bool, cx: &mut Context<Self>) {
        let result = self
            .workspace
            .update(cx, |owner, cx| owner.set_browser_visibility(visible, cx));
        let saved = matches!(result, Ok(Ok(())));
        let ack = serde_json::json!({"saved":saved,"visible":!crate::display_preferences::Display::browser_hidden(cx)});
        if let Some(web) = &self.web {
            let script=format!("window.dispatchEvent(new CustomEvent('gpui-browser-visibility-saved',{{detail:{ack}}}))");
            let _ = web.read(cx).raw().evaluate_script(&script);
        }
    }
}
