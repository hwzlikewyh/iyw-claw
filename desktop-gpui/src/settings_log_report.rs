use super::*;
use gpui_kit::component::date_picker::{DatePickerEvent, DatePickerState};
use gpui_kit::component::input::{Textarea, TextareaState};
use std::path::PathBuf;
const MAX_IMAGES: usize = 5;
const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 20 * 1024 * 1024;
const MAX_DESCRIPTION: usize = 2000;
#[path = "settings_report_fields.rs"]
mod fields;
#[path = "settings_report_images.rs"]
mod images;
#[path = "settings_log_report_view.rs"]
mod view;
use images::Screenshot;
pub(super) struct Report {
    api: Service,
    date: Entity<DatePickerState>,
    description: Entity<TextareaState>,
    images: Vec<Screenshot>,
    context: Value,
    result: Value,
    opened: bool,
    busy: bool,
    error: Option<String>,
}
impl Report {
    pub(super) fn new(api: Service, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let date = cx.new(|cx| DatePickerState::new(w, cx).date_format("%Y-%m-%d"));
        cx.subscribe_in(&date, w, |s, _, event: &DatePickerEvent, w, cx| {
            let DatePickerEvent::Change(value) = event;
            let selected = value
                .start()
                .map(|v| v.date().to_string())
                .unwrap_or_default();
            if selected != s.context["date"].as_str().unwrap_or_default() {
                s.load(w, cx);
            }
        })
        .detach();
        cx.on_release(|s: &mut Self, cx| {
            for image in s.images.drain(..) {
                cx.drop_image(image.render, None);
            }
        })
        .detach();
        let description = cx.new(|cx| {
            TextareaState::new(w, cx).placeholder(label(&["LogReport", "descriptionPlaceholder"]))
        });
        cx.subscribe(&description, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            api,
            date,
            description,
            images: vec![],
            context: Value::Null,
            result: Value::Null,
            opened: false,
            busy: false,
            error: None,
        }
    }
    fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.opened = true;
        self.busy = true;
        self.error = None;
        let date = self.selected_date(cx);
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>(
                        "get_log_report_context",
                        json!({"date":if date.is_empty(){None}else{Some(date)}}),
                    )
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(value) => {
                        s.date.update(cx, |i, cx| {
                            if let Ok(date) = value["date"].as_str().unwrap_or_default().parse() {
                                i.set_date(gpui_kit::base::Date::Single(Some(date)), w, cx);
                            }
                        });
                        s.context = value;
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn selected_date(&self, cx: &App) -> String {
        match self.date.read(cx).date() {
            gpui_kit::base::Date::Single(Some(date)) => date.to_string(),
            _ => String::new(),
        }
    }
    fn pick(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("添加截图".into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(paths))) = picker.await {
                let _ = view.update(cx, |s, cx| s.add_paths(paths, cx));
            }
        })
        .detach();
    }
    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.context.is_null() {
            return;
        }
        if self.selected_date(cx) != self.context["date"].as_str().unwrap_or_default() {
            self.error = Some("日期已变化，请先刷新日志日期后再提交".into());
            cx.notify();
            return;
        }
        let description = self.description.read(cx).value().trim().to_owned();
        if description.is_empty() || description.chars().count() > MAX_DESCRIPTION {
            self.error = Some("请填写 1–2000 字的问题描述".into());
            cx.notify();
            return;
        }
        let (api, images, date) = (
            self.api.clone(),
            self.images.clone(),
            self.context["date"].clone(),
        );
        self.busy = true;
        self.error = None;
        cx.spawn(async move|view,cx|{
            let result=cx.background_executor().spawn(async move{
                use base64::Engine;
                let screenshots=images.iter().map(|image|base64::engine::general_purpose::STANDARD.encode(image.source.bytes())).collect::<Vec<_>>();
                api.call::<Value>("submit_log_report",json!({"request":{"date":date,"description":description,"screenshots":screenshots}}))
            }).await;
            let _=view.update(cx,|s,cx|{s.busy=false;match result{Ok(value)=>{s.result=value;for image in s.images.drain(..){cx.drop_image(image.render,None);}},Err(error)=>s.error=Some(error)}cx.notify();});
        }).detach();
        cx.notify();
    }
}
