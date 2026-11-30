use crate::{motion::DialogLayout, service::Service, workspace::Workspace};
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex, ActiveTheme},
    prelude::FluentBuilder,
    *,
};
use serde_json::{json, Value};
use std::rc::Rc;
struct Picker {
    api: Service,
    windows: Vec<Value>,
    busy: bool,
    error: Option<String>,
}
impl Workspace {
    pub(crate) fn refresh_sharing_available(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |api| {
                let served: Value = api.call("computer_available", json!({}))?;
                if served["available"] != true {
                    return Ok(false);
                }
                let settings: Value = api.call("get_computer_tools_settings", json!({}))?;
                Ok(settings["enabled"] == true)
            },
            |s, r, _| s.delivery.share_available = r.unwrap_or(false),
        );
    }
    pub(crate) fn open_share_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else {
            return;
        };
        let picker = cx.new(|_| Picker { api, windows: vec![], busy: false, error: None });
        let body = picker.clone();
        let guard = picker.downgrade();
        let modal = self.open_native_dialog(
            (
                DialogLayout::Knowledge,
                "共享窗口",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|p| !p.read(cx).busy)),
            ),
            w,
            cx,
        );
        let focus = self.draft.read(cx).focus_handle(cx);
        modal.update(cx, |m, _| m.return_focus_to(focus));
        picker.update(cx, |p, cx| p.update(None, cx));
    }
}
impl Picker {
    fn update(&mut self, change: Option<(String, &'static str)>, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if let Some((id, level)) = change {
                        if id.is_empty() {
                            api.call::<Value>("computer_stop", json!({}))?;
                        } else {
                            api.call::<Value>("computer_share_window", json!({"targetId":id,"level":level}))?;
                        }
                    }
                    api.call::<Vec<Value>>("computer_list_shareable_windows", json!({}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(v) => s.windows = v,
                    Err(e) => s.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn row(&self, item: &Value, cx: &Context<Self>) -> Div {
        let mut row = h_flex().gap_2().w_full().p_2().child(
            v_flex()
                .min_w_0()
                .flex_1()
                .child(div().truncate().child(item["appName"].as_str().unwrap_or_default().to_owned()))
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(item["title"].as_str().unwrap_or_default().to_owned()),
                ),
        );
        for (level, label) in [("none", "不共享"), ("read", "仅查看"), ("control", "允许控制")] {
            let Some(id) = item["targetId"].as_str().map(str::to_owned) else {
                continue;
            };
            let selected = item["level"] == level;
            row = row.child(
                Button::new(SharedString::from(format!("{id}:{level}")))
                    .disabled(
                        self.busy
                            || !item["notGrantable"].is_null()
                            || item["wholeApp"] == true
                            || item["wholeScreen"] == true,
                    )
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .when(selected, |b| b.bg(cx.theme().accent))
                    .child(label)
                    .accessibility_label(format!("{} {label}", item["title"].as_str().unwrap_or_default()))
                    .on_click(cx.listener(move |s, _, _, cx| s.update(Some((id.clone(), level)), cx))),
            );
        }
        row
    }
}
impl Render for Picker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = h_flex()
            .pr_8()
            .gap_3()
            .child(div().flex_1().child("共享窗口"))
            .child(
                Button::new("refresh-windows")
                    .child("刷新")
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, _, cx| s.update(None, cx))),
            )
            .child(
                Button::new("stop-window-sharing")
                    .child("停止共享")
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, _, cx| s.update(Some((String::new(), "none")), cx))),
            );
        v_flex()
            .relative()
            .p_4()
            .gap_3()
            .max_h(w.viewport_size().height - px(32.))
            .child(header)
            .child(crate::dialog_controls::Metrics(1.).close())
            .when_some(self.error.clone(), |p, e| p.child(e))
            .when(self.busy, |p| p.child("正在加载…"))
            .when(self.windows.is_empty() && !self.busy && self.error.is_none(), |p| {
                p.child("没有可共享的窗口")
            })
            .child(
                v_flex()
                    .id("share-windows")
                    .overflow_y_scroll()
                    .children(self.windows.iter().map(|v| self.row(v, cx))),
            )
    }
}
