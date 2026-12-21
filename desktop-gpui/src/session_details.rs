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
    load_task: Option<Task<()>>,
    error: bool,
    model_name: Option<String>,
    model_key: Option<(String, String)>,
    model_task: Option<Task<()>>,
    runtime: Option<String>,
    watch: Option<Task<()>>,
    copied: [Option<Task<()>>; 2],
}

impl Details {
    fn new(api: Service, data: (Value, Value, Option<String>), cx: &mut Context<Self>) -> Self {
        let (summary, stats, label) = data;
        let model_key = label.as_ref().and_then(|_| model_key(&summary));
        let mut details = Self {
            api,
            summary,
            stats,
            loading: false,
            load_task: None,
            error: false,
            model_name: label,
            model_key,
            model_task: None,
            runtime: None,
            watch: None,
            copied: [None, None],
        };
        details.sync_identity(cx);
        if format::needs_points(&details.summary, &details.stats) {
            details.load(details.stats.is_object(), cx);
        }
        details
    }
    fn load(&mut self, refresh: bool, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let Some(id) = self.summary["id"].as_i64().and_then(|id| i32::try_from(id).ok()) else {
            return;
        };
        self.loading = true;
        self.error = false;
        let api = self.api.clone();
        self.load_task = Some(cx.spawn(async move |view, cx| {
            let result = cx.background_executor()
                .spawn(async move { read_details(&api, id, refresh) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.loading = false;
                match result {
                    Ok((summary, stats, stale)) => {
                        if !stale || refresh {
                            s.summary = summary;
                            s.sync_identity(cx);
                        }
                        if format::total(&stats).is_some() || format::total(&s.stats).is_none() {
                            s.stats = stats;
                        }
                        if !refresh && (stale || format::needs_points(&s.summary, &s.stats)) {
                            s.load(true, cx);
                        }
                    }
                    Err(error) => {
                        eprintln!("读取会话详情失败，id={id}：{error}");
                        s.error = true;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn sync_identity(&mut self, cx: &mut Context<Self>) {
        self.sync_connection(cx);
        let key = model_key(&self.summary);
        if self.model_key == key {
            return;
        }
        self.model_task = None;
        self.model_key = key.clone();
        self.model_name = key.as_ref().map(|(_, id)| id.clone());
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
                    Ok::<_, String>(model_name(&models, &model))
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
        let details = cx.new(|cx| Self::new(api, (data.0, data.1, None), cx));
        w.open_dialog(cx, move |dialog, w, cx| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            dialog
                .centered()
                .close_button(false)
                .p_0()
                .w(px(576.).min(w.viewport_size().width - px(32.)))
                .rounded(px(10.))
                .child(frame(details.clone(), w, cx))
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
        let active = self.active(chat.id);
        let model = chat.model.as_deref()
            .or_else(|| self.session_usage.last_model.as_deref().filter(|_| active));
        let label = self.controls.catalogs.get(&chat.agent_type)
            .and_then(|catalog| model_name(&catalog.models, model?));
        let summary = json!({"id":chat.id,"agent_type":chat.agent_type,"title":chat.title,"model":model,
            "external_id":chat.external_id,"status":chat.status,"git_branch":chat.git_branch,
            "created_at":chat.created_at,"updated_at":chat.updated_at});
        let stats = if active { self.session_usage.stats.clone() } else { Value::Null };
        let details = cx.new(|cx| Details::new(api, (summary, stats, label), cx));
        self.open_native_dialog(
            (
                crate::motion::DialogLayout::SessionDetails,
                "会话详情",
                Rc::new(move |w, cx| frame(details.clone(), w, cx).into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        );
    }
}

fn read_details(api: &Service, id: i32, refresh: bool) -> Result<(Value, Value, bool), String> {
    let mut data = api.history(id, (None, refresh))?;
    let mut summary = data["summary"].take();
    if summary["id"].as_i64() != Some(i64::from(id)) {
        return Err("会话详情与当前会话不匹配".into());
    }
    if summary["model"].is_null() {
        if let Some(model) = data["turns"].as_array().into_iter().flatten().rev()
            .find_map(|t| t["model"].as_str().filter(|m| !m.is_empty()))
        {
            summary["model"] = json!(model);
        }
    }
    Ok((summary, format::history_stats(&data), data["history_stale"] == true))
}

fn model_key(summary: &Value) -> Option<(String, String)> {
    summary["agent_type"].as_str()
        .zip(summary["model"].as_str())
        .filter(|(_, model)| !model.trim().is_empty())
        .map(|(a, m)| (a.to_owned(), m.trim().to_owned()))
}

fn model_name(models: &[crate::selector_data::Model], model: &str) -> Option<String> {
    let id = model.strip_prefix("iyw-claw/").unwrap_or(model);
    models.iter().find(|m| m.id.eq_ignore_ascii_case(id))
        .or_else(|| models.iter().find(|m| m.name == model))
        .filter(|m| !m.name.is_empty() && m.name != m.id)
        .map(|m| m.name.clone())
}

fn frame(details: Entity<Details>, window: &Window, cx:&App) -> Div {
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
        .child(crate::dialog_controls::Metrics::new(1., cx).close())
}
