use super::*;
use serde::Deserialize;
#[derive(Deserialize)]
struct Event {
    view: String,
    action: String,
}
impl Settings {
    pub(super) fn open_body(&mut self, w: &Window, cx: &mut Context<Self>) {
        let view_id = uuid::Uuid::new_v4().to_string();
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
                        if event.action == "close" {
                            s.dismiss(w, cx);
                        }
                    });
                })
                .detach();
        });
        let target = cx.weak_entity();
        crate::web_mount::mount(builder, w, cx, move |result, _, cx| {
            let _ = target.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                match result {
                    Ok(mut web) => {
                        if s.drawer {
                            web.hide();
                        }
                        s.web = Some(cx.new(|_| web));
                    }
                    Err(err) => {
                        eprintln!("设置页面 {} 初始化失败：{err}", s.section.key);
                        s.error = Some(format!("打开设置失败：{err}"));
                    }
                }
                cx.notify();
            });
        });
    }
}
