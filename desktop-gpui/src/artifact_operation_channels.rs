use super::*;
use std::collections::HashMap;
use std::sync::OnceLock;

type RequestKey = (i32, i64, Option<i32>);
#[derive(Default)]
struct Requests(HashMap<RequestKey, (String, bool)>);
impl Global for Requests {}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Target {
    channel_id: i32,
    name: String,
    target_name: Option<String>,
    error: Option<String>,
}

impl ArtifactOperations {
    pub(super) fn load_channels(&mut self, cx: &mut Context<Self>) {
        if self.channel_task.is_some() {
            return;
        }
        self.channel_error = false;
        let task = self.api.read_async::<Vec<Target>>(
            cx.background_executor(),
            "list_artifact_channel_targets",
            json!({}),
        );
        self.channel_task = Some(cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |s, cx| {
                s.channel_task = None;
                match result {
                    Ok(targets) => s.channels = Some(targets),
                    Err(error) => {
                        eprintln!("读取成果发送目标失败：{error}");
                        s.channel_error = true;
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn channel_menu(&self, mut menu: PopupMenu, item: Artifact, cx: &Context<Self>) -> PopupMenu {
        if item.status != "available" {
            return menu;
        }
        if self.channel_error {
            let owner = cx.weak_entity();
            return menu
                .separator()
                .item(PopupMenuItem::new(label("loadFailed")).on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |s, cx| s.load_channels(cx));
                }));
        }
        let Some(targets) = &self.channels else {
            return menu
                .separator()
                .item(PopupMenuItem::new(label("loading")).disabled(true));
        };
        if targets.is_empty() {
            return menu;
        }
        menu = menu.separator();
        for target in targets {
            let mut title = label("sendTo").replace("{name}", &target.name);
            if let Some(name) = &target.target_name {
                title.push_str(&format!(" · {name}"));
            }
            if let Some(error) = &target.error {
                title.push_str(&format!(" ({})", error_label(error)));
            }
            menu = self.channel_entry(
                menu,
                (&item, Some(target.channel_id)),
                (title, target.error.is_some()),
                cx,
            );
        }
        if targets.len() > 1 {
            menu = self.channel_entry(
                menu,
                (&item, None),
                (label("sendAll"), targets.iter().all(|t| t.error.is_some())),
                cx,
            );
        }
        menu
    }

    fn channel_entry(
        &self,
        menu: PopupMenu,
        (item, channel): (&Artifact, Option<i32>),
        (title, disabled): (String, bool),
        cx: &Context<Self>,
    ) -> PopupMenu {
        let (owner, item) = (cx.weak_entity(), item.clone());
        menu.item(
            PopupMenuItem::new(title)
                .icon(Icon::from(IconName::Send))
                .disabled(disabled || self.busy)
                .on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |s, cx| s.send_channel((item.clone(), channel), cx));
                }),
        )
    }

    fn send_channel(&mut self, (item, channel): (Artifact, Option<i32>), cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let key = (item.conversation_id, item.id, channel);
        let Some(request) = reserve_request(key, cx) else {
            self.report(Ok("仍在发送中，请稍候"), cx);
            return;
        };
        self.busy = true;
        self.error = false;
        self.notice = Some(label("sending"));
        let task = self.send_task((&item, key.2, &request), cx);
        cx.spawn(async move |view, cx| {
            let result = task.await;
            settle_request(key, &request, &result, cx);
            let _ = view.update(cx, |s, cx| s.finish_send(key, result, cx));
        })
        .detach();
        cx.notify();
    }

    fn send_task(
        &self,
        (item, channel, request): (&Artifact, Option<i32>, &str),
        cx: &Context<Self>,
    ) -> gpui_kit::Task<Result<Value, String>> {
        self.api.read_async::<Value>(
            cx.background_executor(),
            "send_artifact_to_channels",
            json!({"params":{"artifactId":item.id,"conversationId":item.conversation_id,
                "channelId":channel,"requestId":request}}),
        )
    }

    fn finish_send(&mut self, key: RequestKey, result: Result<Value, String>, cx: &mut Context<Self>) {
        self.busy = false;
        match result {
            Ok(result) => {
                self.error = result["status"] != "success";
                self.notice = Some(details(&result));
            }
            Err(error) => {
                eprintln!("成果发送回执未确认，artifact={}：{error}", key.1);
                self.error = true;
                self.notice = Some(label("unknown"));
            }
        }
        cx.notify();
    }
}

fn reserve_request(key: RequestKey, cx: &mut Context<ArtifactOperations>) -> Option<String> {
    if !cx.has_global::<Requests>() {
        cx.set_global(Requests::default());
    }
    let request = cx
        .global_mut::<Requests>()
        .0
        .entry(key)
        .or_insert_with(|| (uuid::Uuid::new_v4().to_string(), false));
    if request.1 {
        return None;
    }
    request.1 = true;
    Some(request.0.clone())
}

fn settle_request(key: RequestKey, id: &str, result: &Result<Value, String>, cx: &mut gpui_kit::AsyncApp) {
    let _ = cx.update(|cx| {
        let requests = &mut cx.global_mut::<Requests>().0;
        let pending = result.as_ref().map_or(true, |r| {
            r["delivery_unknown"] == true || matches!(r["status"].as_str(), Some("processing" | "unknown"))
        });
        if pending {
            if let Some(request) = requests.get_mut(&key).filter(|request| request.0 == id) {
                request.1 = false;
            }
        } else {
            requests.remove(&key);
        }
    });
}

fn catalog() -> &'static Value {
    static ZH: OnceLock<Value> = OnceLock::new();
    let catalog = if crate::native_language::english() {
        crate::native_language::catalog()
    } else {
        ZH.get_or_init(|| {
            serde_json::from_str(include_str!("../../src/i18n/messages/zh-CN.json"))
                .expect("Chinese messages")
        })
    };
    &catalog["Folder"]["taskArtifacts"]["channelSend"]
}
fn label(key: &str) -> String {
    catalog()[key]
        .as_str()
        .or(catalog()["unknown"].as_str())
        .unwrap_or("发送结果待确认")
        .into()
}
fn error_label(key: &str) -> String {
    catalog()["errors"][key].as_str().unwrap_or("发送失败").into()
}
fn details(result: &Value) -> String {
    let mut parts = vec![
        result["channel_name"].as_str().unwrap_or_default().to_owned(),
        label(result["status"].as_str().unwrap_or("unknown")),
    ];
    for key in ["error", "reason", "message_error", "file_error"] {
        if let Some(error) = result[key].as_str() {
            parts.push(error_label(error));
        }
    }
    for item in result["artifact_errors"].as_array().into_iter().flatten() {
        if let Some(error) = item["error"].as_str() {
            parts.push(error_label(error));
        }
    }
    parts.extend(result["items"].as_array().into_iter().flatten().map(details));
    parts.retain(|s| !s.is_empty());
    parts.dedup();
    parts.join("：")
}
