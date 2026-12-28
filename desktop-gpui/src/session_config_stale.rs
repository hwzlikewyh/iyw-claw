use super::*;
use serde_json::{json, Value};

#[derive(Default)]
pub(crate) struct Drift {
    binding: String,
    config: Option<&'static str>,
    ignored: bool,
    connectors: bool,
    revision: Option<u64>,
    reconnecting: bool,
    connecting: bool,
}
impl Drift {
    pub(crate) fn preparing(&self, binding: &str) -> bool {
        self.binding == binding && (self.connecting || self.reconnecting)
    }
    fn bind(&mut self, id: &str) {
        if self.binding != id {
            *self = Self { binding: id.into(), ..Default::default() };
        }
    }
    fn title(&self) -> Option<&'static str> {
        if self.connectors {
            Some("本次对话的连接器选择已更新")
        } else if self.ignored {
            None
        } else {
            self.config
        }
    }
}
impl Workspace {
    pub(crate) fn read_config_drift(&mut self, data: &Value) {
        let Some(id) = self.connection.as_deref() else { return };
        if data["connection_id"].as_str() != Some(id) {
            return;
        }
        let notice = &mut self.controls.drift;
        notice.bind(id);
        notice.connecting = data["status"] == "connecting";
        let title = if data["config_stale"] != true {
            None
        } else if data["config_stale_kind"] == "model_provider" {
            Some("模型供应商已更新")
        } else {
            Some("智能体配置已更新")
        };
        if title != notice.config {
            notice.ignored = false;
        }
        notice.config = title;
    }
    pub(crate) fn check_config_change(&mut self, cx: &mut Context<Self>) {
        let (Some(binding), Some(id)) = (self.connection.clone(), self.tab_id()) else { return };
        if !self.api.as_ref().is_some_and(|api| api.owns_connection(id, &binding)) {
            return;
        }
        self.run(
            cx,
            move |api| api.call::<Value>("acp_get_session_snapshot", json!({"connectionId":binding})),
            move |s, result, _| {
                let Ok(data) = result else { return };
                if s.active(id) && data["connection_id"].as_str() == s.connection.as_deref() {
                    s.controls.drift.ignored = false;
                    s.read_config_drift(&data);
                }
            },
        );
    }
    pub(crate) fn check_connector_change(&mut self, id: i32, revision: u64, cx: &mut Context<Self>) {
        let Some(binding) = self.connection.clone().filter(|_| self.active(id)) else { return };
        if !self.api.as_ref().is_some_and(|api| api.owns_connection(id, &binding)) {
            return;
        }
        self.controls.drift.bind(&binding);
        if self.controls.drift.revision.is_some_and(|old| old >= revision) {
            return;
        }
        self.controls.drift.revision = Some(revision);
        self.run(
            cx,
            move |api| {
                api.call::<Value>("mcp_conversation_get", json!({"conversationId":id,"agentType":null}))
            },
            move |s, result, _| {
                if !s.active(id)
                    || s.connection.as_ref() != Some(&binding)
                    || s.controls.drift.revision != Some(revision)
                {
                    return;
                }
                match result {
                    Ok(data) if data["revision"] == revision => {
                        s.controls.drift.connectors = data["reconnect_required"] == true
                    }
                    Err(_) => {
                        s.controls.drift.revision = None;
                        eprintln!("连接器更改状态回读失败");
                    }
                    _ => {}
                }
            },
        );
    }
    pub(super) fn stale_notice(&self, cx: &Context<Self>) -> Option<Div> {
        let id = self.tab_id()?;
        let binding = self.connection.as_ref()?;
        let drift = &self.controls.drift;
        if drift.binding != *binding || !self.api.as_ref()?.owns_connection(id, binding) {
            return None;
        }
        let title = drift.title()?;
        let busy = drift.reconnecting || drift.connecting;
        let disabled = busy || self.streaming || self.busy || self.pending || self.controls.saving.is_some();
        let colors = crate::appearance::Colors::get(cx);
        let amber = Hsla::from(rgb(if colors.dark { 0xfcd34d } else { 0xb45309 }));
        let reconnect = Button::new("apply-session-settings")
            .outline()
            .h_7()
            .px_2()
            .text_xs()
            .label(if busy { "正在重连…" } else { "重连以应用" })
            .disabled(disabled)
            .loading(busy)
            .icon(gpui_kit::assets::IconName::RefreshCw)
            .tooltip(if self.streaming { "当前回合结束后可重连" } else { "重连以应用" })
            .on_click(cx.listener(|s, _, _, cx| s.reapply_config(cx)));
        let dismiss = Button::new("dismiss-session-settings")
            .ghost()
            .size_6()
            .icon(gpui_kit::assets::IconName::X)
            .accessibility_label("忽略")
            .tooltip("忽略")
            .disabled(busy)
            .on_click(cx.listener(|s, _, _, cx| {
                let notice = &mut s.controls.drift;
                if notice.connectors {
                    notice.connectors = false;
                } else {
                    notice.ignored = true;
                }
                cx.notify();
            }));
        Some(
            h_flex()
                .w_full()
                .px_3()
                .py_2()
                .bg(amber.opacity(0.1))
                .border_b_1()
                .border_color(amber.opacity(0.3))
                .justify_center()
                .text_color(amber)
                .text_xs()
                .child(
                    h_flex()
                        .w_full()
                        .max_w(rems(56.))
                        .gap_2()
                        .flex_wrap()
                        .child(div().min_w_0().flex_1().child(format!(
                            "{title}。当前会话仍在使用旧配置，重连后生效（对话历史不会丢失）。"
                        )))
                        .child(h_flex().gap_1().child(reconnect).child(dismiss)),
                ),
        )
    }
    fn reapply_config(&mut self, cx: &mut Context<Self>) {
        let (Some(chat), Some(folder), Some(old)) =
            (self.selected.clone(), self.project.clone(), self.connection.clone())
        else {
            return;
        };
        if self.controls.drift.reconnecting
            || self.pending
            || self.busy
            || self.streaming
            || self.controls.saving.is_some()
            || !self.api.as_ref().is_some_and(|api| api.owns_connection(chat.id, &old))
        {
            return;
        }
        let choice = self.connect_selection(cx);
        let id = chat.id;
        let epoch = self.epoch;
        self.watch.take();
        self.controls.drift.reconnecting = true;
        self.pending = true;
        self.run(
            cx,
            move |api| api.resume_binding((&folder, &chat), &old, &choice),
            move |s, result, cx| {
                if s.epoch != epoch || !s.active(id) {
                    return;
                }
                s.pending = false;
                s.controls.drift.reconnecting = false;
                match result {
                    Ok(binding) => {
                        s.controls.drift = Default::default();
                        s.snapshot_after = None;
                        s.controls.error = None;
                        s.observe(id, binding, cx);
                    }
                    Err(_) => {
                        eprintln!("应用会话配置时重连失败");
                        s.controls.error = Some("重连会话失败，请稍后重试。".into());
                        if let Some(old) = s.connection.clone() {
                            s.observe(id, old, cx);
                        }
                    }
                }
            },
        );
        cx.notify();
    }
}
