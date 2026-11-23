use crate::workspace::Workspace;
use gpui_kit::{
    component::{button::Button, v_flex, WindowExt},
    *,
};
use serde_json::{json, Value};

struct UpdateCheck {
    api: crate::service::Service,
    result: Option<Result<Value, String>>,
}
impl UpdateCheck {
    fn query(&mut self, cx: &mut Context<Self>) {
        self.result = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call("check_app_update", json!({})) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.result = Some(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
impl Render for UpdateCheck {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_3();
        match &self.result {
            None => body.child("正在检查更新…"),
            Some(Err(message)) => body.child(message.clone()).child(
                Button::new("retry-update")
                    .outline()
                    .label("重试")
                    .on_click(cx.listener(|s, _, _, cx| s.query(cx))),
            ),
            Some(Ok(data)) => {
                let current = data["currentVersion"].as_str().unwrap_or("—");
                body = body.child(format!("当前版本　v{current}"));
                if let Some(version) = data["update"]["version"].as_str() {
                    body = body.child(format!("发现新版本 v{version}"));
                    if let Some(notes) = data["update"]["body"].as_str() {
                        body = body.child(notes.to_owned());
                    }
                } else {
                    body = body.child("当前已是最新版本");
                }
                body.child(
                    Button::new("close-update")
                        .outline()
                        .label("关闭")
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                )
            }
        }
    }
}
impl Workspace {
    pub fn check_update_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let panel = cx.new(|cx| {
            let mut s = UpdateCheck { api, result: None };
            s.query(cx);
            s
        });
        self.open_workspace_dialog(w, cx, move |dialog, _, _| {
            dialog.title("检查更新").child(panel.clone())
        });
    }
}
