use crate::{appearance::Colors, service::Service, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        h_flex, v_flex, Icon, WindowExt,
    },
    prelude::FluentBuilder,
    *,
};
use serde_json::{json, Value};
use std::{rc::Rc, time::Duration};

#[path = "session_details_connection.rs"]
mod connection;
#[path = "session_details_format.rs"]
pub(crate) mod format;
#[path = "session_details_metadata.rs"]
mod metadata;
#[path = "session_details_view.rs"]
mod view;

pub(crate) struct Details {
    api: Service,
    summary: Value,
    stats: Value,
    loading: bool,
    error: bool,
    model_name: Option<String>,
    model_key: Option<(String, String)>,
    model_task: Option<Task<()>>,
    runtime: Option<String>,
    watch: Option<Task<()>>,
    copied: [Option<Task<()>>; 2],
}

impl Details {
    fn new(api: Service, data: (Value, Value), cx: &mut Context<Self>) -> Self {
        let (summary, stats) = data;
        let mut details = Self {
            api,
            summary,
            stats,
            loading: false,
            error: false,
            model_name: None,
            model_key: None,
            model_task: None,
            runtime: None,
            watch: None,
            copied: [None, None],
        };
        details.sync_identity(cx);
        if details.stats["total_usage"]["estimated_points"].is_null() {
            details.load(cx);
        }
        details
    }
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let Some(id) = self.summary["id"]
            .as_i64()
            .and_then(|id| i32::try_from(id).ok())
        else {
            return;
        };
        self.loading = true;
        self.error = false;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut data = api.history(id, (None, true))?;
                    let mut summary = data["summary"].take();
                    if summary["model"].is_null() {
                        if let Some(model) = data["turns"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .rev()
                            .find_map(|t| t["model"].as_str().filter(|m| !m.is_empty()))
                        {
                            summary["model"] = json!(model);
                        }
                    }
                    Ok::<_, String>((summary, format::history_stats(&mut data)))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.loading = false;
                match result {
                    Ok((summary, stats)) => {
                        s.summary = summary;
                        if !stats.is_null() {
                            s.stats = stats;
                        }
                        s.sync_identity(cx);
                    }
                    Err(error) => {
                        eprintln!("读取会话详情失败，id={id}：{error}");
                        s.error = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn sync_identity(&mut self, cx: &mut Context<Self>) {
        self.sync_connection(cx);
        let key = self.summary["agent_type"]
            .as_str()
            .zip(self.summary["model"].as_str())
            .filter(|(_, model)| !model.trim().is_empty())
            .map(|(a, m)| (a.to_owned(), m.trim().to_owned()));
        if self.model_key == key {
            return;
        }
        self.model_task = None;
        self.model_key = key.clone();
        self.model_name = key.as_ref().map(|_| String::from("模型未知"));
        let Some((agent, model)) = key else {
            return;
        };
        let api = self.api.clone();
        self.model_task = Some(cx.spawn(async move |view, cx| {
            let name = cx
                .background_executor()
                .spawn(async move {
                    let data = api.call("iyw_account_list_models", json!({"agentType":agent}))?;
                    let models = crate::selector_data::Model::parse(&data)?;
                    let id = model.strip_prefix("iyw-claw/").unwrap_or(&model);
                    let found = models
                        .iter()
                        .find(|m| m.id.eq_ignore_ascii_case(id))
                        .or_else(|| models.iter().find(|m| m.name == model));
                    Ok::<_, String>(found.filter(|m| m.name != m.id).map(|m| m.name.clone()))
                })
                .await;
            if let Ok(Some(name)) = name {
                let _ = view.update(cx, |s, cx| {
                    s.model_name = Some(name);
                    cx.notify();
                });
            }
        }));
    }
    pub(crate) fn open_settings(api: Service, data: (Value, Value), w: &mut Window, cx: &mut App) {
        let details = cx.new(|cx| Self::new(api, data, cx));
        w.open_dialog(cx, move |dialog, w, _| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            dialog
                .centered()
                .close_button(false)
                .p_0()
                .w(px(576.).min(w.viewport_size().width - px(32.)))
                .rounded(px(10.))
                .child(frame(details.clone(), w))
        });
    }
}
impl Workspace {
    pub(crate) fn show_session_details(
        &mut self,
        chat: &crate::service::Conversation,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(api) = self.api.clone() else {
            return;
        };
        let summary = json!({"id":chat.id,"agent_type":chat.agent_type,"title":chat.title,"model":chat.model,
            "external_id":chat.external_id,"status":chat.status,"created_at":chat.created_at,"updated_at":chat.updated_at});
        let details = cx.new(|cx| Details::new(api, (summary, Value::Null), cx));
        self.open_native_dialog(
            (
                crate::motion::DialogLayout::SessionDetails,
                "会话详情",
                Rc::new(move |w, _| frame(details.clone(), w).into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        );
    }
}

fn frame(details: Entity<Details>, window: &Window) -> Div {
    let padding = if window.viewport_size().width < px(640.) {
        20.
    } else {
        24.
    };
    v_flex()
        .relative()
        .p(px(padding))
        .gap_4()
        .child(
            div()
                .id("session-details-title")
                .role(Role::Heading)
                .aria_label("会话详情")
                .text_lg()
                .line_height(rems(1.75))
                .font_weight(FontWeight::MEDIUM)
                .child("会话详情"),
        )
        .child(details)
        .child(crate::dialog_controls::Metrics(1.).close())
}
