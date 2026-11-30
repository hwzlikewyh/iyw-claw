use super::*;

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
enum Event {
    PluginWindowReady { error: Option<String> },
    PluginCloseGuard { instance: String },
    ClosePluginWindow,
    ReadPluginModel { request: String, conversation: i64 },
}
#[derive(Deserialize)]
struct Message {
    view: String,
    #[serde(flatten)]
    event: Event,
}

impl PluginWindow {
    pub(super) fn load(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        match self.builder(w, cx) {
            Err(error) => self.ready(Some(error), w, cx),
            Ok(builder) => {
                let owner = cx.weak_entity();
                crate::web_mount::mount(builder, w, cx, move |result, w, cx| {
                    let _ = owner.update(cx, |s, cx| match result {
                        Ok(web) => {
                            s.web = Some(cx.new(|_| web));
                            cx.notify();
                        }
                        Err(error) => s.ready(Some(error), w, cx),
                    });
                });
            }
        }
    }

    fn builder(
        &self,
        w: &Window,
        cx: &Context<Self>,
    ) -> Result<wry::WebViewBuilder<'static>, String> {
        let source = self.source.read(cx);
        let api = source.api.as_ref().ok_or("原工作台连接已关闭")?;
        let mut url =
            url::Url::parse(&format!("{}/plugin-window", api.origin)).map_err(|e| e.to_string())?;
        url.query_pairs_mut()
            .append_pair("pluginWindows", "1")
            .append_pair("view", &self.key)
            .append_pair(
                "conversationId",
                &self.input.conversation.unwrap_or_default().to_string(),
            )
            .append_pair("pluginSlug", &self.input.slug)
            .append_pair("appKey", &self.input.app_key)
            .append_pair("version", &self.input.version)
            .append_pair("label", &self.input.label);
        let origin = url.origin();
        let key = self.key.clone();
        let page = cx.weak_entity();
        let context = w.to_async(cx);
        Ok(api
            .panel_builder(url.as_str(), cx)?
            .with_ipc_handler(move |request| {
                if !url::Url::parse(&request.uri().to_string()).is_ok_and(|u| {
                    u.origin() == origin && u.path().trim_end_matches('/') == "/plugin-window"
                }) {
                    return;
                }
                let Ok(message) = serde_json::from_str::<Message>(request.body()) else {
                    return;
                };
                if message.view != key {
                    return;
                }
                let page = page.clone();
                context
                    .spawn(async move |cx| {
                        let _ = page.update_in(cx, |s, w, cx| s.handle(message.event, w, cx));
                    })
                    .detach();
            }))
    }

    fn handle(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::PluginWindowReady { error } => self.ready(error, w, cx),
            Event::PluginCloseGuard { instance } => self.instance = Some(instance),
            Event::ClosePluginWindow => w.remove_window(),
            Event::ReadPluginModel {
                request,
                conversation,
            } => self.reply_model(&request, conversation, cx),
        }
    }

    fn reply_model(&self, request: &str, conversation: i64, cx: &App) {
        let (Ok(request), Some(web)) = (uuid::Uuid::parse_str(request), &self.web) else {
            return;
        };
        let result = self.model(conversation, cx);
        let detail = result.unwrap_or_else(|error| serde_json::json!({"error":error}));
        if let Err(error) = web.read(cx).raw().evaluate_script(&format!(
            "window.dispatchEvent(new CustomEvent('gpui-plugin-model-{request}',{{detail:{detail}}}))")) {
            eprintln!("回复独立插件模型失败：{error}");
        }
    }

    fn model(&self, conversation: i64, cx: &App) -> Result<serde_json::Value, String> {
        let source = self.source.read(cx);
        let owner = source.owner.upgrade().ok_or("原工作台已关闭")?;
        let workspace = owner.read(cx);
        if self.input.conversation != Some(conversation) || workspace.epoch != source.epoch {
            return Err("原会话连接已变化，请重新打开插件".into());
        }
        let scope = (source.agent.clone(), source.scope.1);
        let selection = if source.matches(workspace) {
            workspace.selector_selection()
        } else {
            workspace
                .controls
                .selections
                .get(&scope)
                .cloned()
                .ok_or("请回到原会话刷新模型")?
        };
        let id = selection
            .values
            .get("model")
            .map(String::as_str)
            .unwrap_or_default();
        let name = workspace
            .controls
            .catalogs
            .get(&source.agent)
            .and_then(|catalog| catalog.models.iter().find(|model| model.id == id))
            .map_or(id, |model| model.name.as_str());
        Ok(serde_json::json!({"agent":source.agent,"modelId":id,"modelName":name}))
    }
}
