use super::*;

impl Detail {
    pub(super) fn load(&mut self, api: Service, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        let item = self.item.clone();
        let version = self.selected.clone();
        let need_versions = self.versions.is_empty();
        self.tree = Default::default();
        self.version_error = false;
        self.data = None;
        self.request = Some(cx.spawn(async move |view, cx| {
            let connector = item.section == "connectors";
            let (command, params) = if connector {
                (
                    "mcp_get_marketplace_server_detail",
                    json!({"providerId":item.source.trim_start_matches("provider:"),"serverId":item.id}),
                )
            } else {
                ("skill_market_detail", json!({"id":item.id,"version":version}))
            };
            let result = api.read_async::<Value>(cx.background_executor(), command, params).await;
            let accepted = view.update(cx, |s, cx| s.accept_detail(result, cx));
            if !matches!(accepted, Ok(true)) || connector || !need_versions {
                return;
            }
            let result = api
                .read_async::<Vec<Value>>(
                    cx.background_executor(),
                    "skill_market_list_versions",
                    json!({"id":item.id}),
                )
                .await;
            let _ = view.update(cx, |s, cx| {
                match result {
                    Ok(rows) => s.versions = rows,
                    Err(_) => s.version_error = true,
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn accept_detail(&mut self, result: Result<Value, String>, cx: &mut Context<Self>) -> bool {
        self.loading = false;
        match result {
            Ok(data) if self.selected.as_ref().is_some_and(|v| data["currentVersion"]["version"] != *v) => {
                self.error = Some("返回的版本不一致，请重新加载。".into());
            }
            Ok(mut data) => {
                self.tree = files::Tree::new(&data["files"]);
                if let Some(obj) = data.as_object_mut() {
                    obj.remove("files");
                }
                self.data = Some(data);
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
        self.data.is_some()
    }
}
