use super::{json, Host, Value};
use crate::browser::state::BrowserState;
use crate::browser::BrowserDownloadStatus;

pub(super) fn downloads(state: &BrowserState) -> Vec<Value> {
    state
        .downloads
        .values()
        .map(|item| {
            json!({
                "id":item.id, "filename":item.suggested_filename, "status":item.status,
                "received":item.received_bytes, "total":item.total_bytes,
                "path":item.completed_path
            })
        })
        .collect()
}

pub(super) fn prompt(state: &BrowserState, tab: &str) -> Option<Value> {
    if let Some(item) = state.dialogs.values().find(|item| item.tab_id == tab) {
        return Some(json!({"tab":tab, "id":item.id, "kind":item.kind,
            "message":item.message,"initial":item.default_prompt}));
    }
    state
        .file_choosers
        .values()
        .find(|item| item.tab_id == tab)
        .map(|item| json!({"tab":tab,"id":item.id,"kind":item.mode}))
}

impl Host {
    pub(super) async fn answer(
        &self,
        tab: String,
        id: String,
        (accept, text): (bool, Option<String>),
    ) -> Result<(), String> {
        let generations = self.active_generations(&tab).await?;
        if !self
            .manager
            .state
            .read()
            .await
            .dialogs
            .get(&id)
            .is_some_and(|item| item.tab_id == tab)
        {
            return Err("网页对话框已关闭".into());
        }
        self.manager
            .answer_browser_dialog(&id, generations, accept, text)
            .await
            .map(|_| ())
            .map_err(|e| e.message)
    }

    pub(super) async fn choose(
        &self,
        tab: String,
        id: String,
        files: Vec<String>,
    ) -> Result<(), String> {
        let generations = self.active_generations(&tab).await?;
        if !self
            .manager
            .state
            .read()
            .await
            .file_choosers
            .get(&id)
            .is_some_and(|item| item.tab_id == tab)
        {
            return Err("网页文件选择已失效".into());
        }
        self.manager
            .choose_browser_files(&id, generations, files)
            .await
            .map(|_| ())
            .map_err(|e| e.message)
    }

    pub(super) async fn cancel_download(&self, id: &str) -> Result<(), String> {
        let ongoing = self
            .manager
            .state
            .read()
            .await
            .downloads
            .get(id)
            .is_some_and(|item| item.status == BrowserDownloadStatus::InProgress);
        if !ongoing {
            return Ok(());
        }
        self.manager
            .cancel_browser_download(id)
            .await
            .map(|_| ())
            .map_err(|e| e.message)
    }
}

impl Host {
    pub(super) async fn find(
        &self,
        tab: &str,
        text: String,
        backwards: bool,
    ) -> Result<(), String> {
        if text.is_empty() || text.len() > 4096 {
            return Err("请输入有效的查找内容。".into());
        }
        let script = format!("window.find({},false,{},true)", json!(text), backwards);
        self.page_action(tab, script).await
    }

    pub(super) async fn page_action(&self, tab: &str, script: String) -> Result<(), String> {
        self.manager
            .ensure_managed_browser_enabled()
            .map_err(|e| e.message)?;
        self.active_generations(tab).await?;
        let target = self
            .manager
            .tabs
            .action_target(tab)
            .await
            .map_err(|e| e.message)?;
        let lease = self
            .manager
            .acquire_user_control(tab)
            .await
            .map_err(|e| e.message)?;
        let result = target
            .cli
            .run_pinned(
                &target.session,
                &target.cdp_url,
                &["eval", &script],
                std::time::Duration::from_secs(5),
                self.manager.shutdown_cancellation().await,
            )
            .await;
        lease.finish().await;
        result.map(|_| ()).map_err(|e| e.message)
    }
}

impl Host {
    pub(super) async fn add_control_status(&self, tab: &str, snapshot: &mut Value) {
        if let Some(gate) = self.manager.control_gate(tab).await {
            snapshot["held"] = json!(
                gate.snapshot().await.status == crate::browser::BrowserControlStatus::UserHeld
            );
        }
        let requests = self.manager.user_action_requests.lock().await;
        if let Some(request) = requests.values().find(|r| r.snapshot.browser_tab_id == tab) {
            snapshot["reason"] = json!(request.snapshot.reason);
        }
    }

    pub(super) async fn reply(&mut self, text: &str) -> Value {
        use super::Request;
        // arbitrary_precision 下先还原 JSON 数字，避免内部标签枚举将小数当作映射。
        let command =
            serde_json::from_str::<Value>(text).and_then(serde_json::from_value::<Request>);
        let input = matches!(&command, Ok(Request::Input { .. }));
        let result = match command {
            Ok(Request::Transfer {
                tab,
                destination,
                index,
                generation,
                frame,
            }) => {
                return self
                    .transfer((&tab, &destination, index), (generation, frame))
                    .await;
            }
            Ok(Request::Focus { tab }) => {
                if !self.manager.is_native_browser().await {
                    let _ = self.focus_page(&tab).await;
                }
                return json!({"ack":true});
            }
            Ok(Request::Activity { tab }) => {
                if self.manager.is_native_browser().await
                    && self.active_generations(&tab).await.is_ok()
                {
                    let _ = self.manager.record_user_input(&tab, true).await;
                }
                return json!({"ack":true});
            }
            Ok(Request::PageTool { tab, serial, tool }) => {
                return self.tool_reply(&tab, serial, tool).await;
            }
            Ok(request) => self.apply(request).await,
            Err(_) => Err("无法读取浏览器请求".into()),
        };
        if input && result.is_ok() {
            return json!({"ack":true});
        }
        let mut snapshot = self.snapshot().await;
        if let Err(error) = result {
            snapshot["error"] = Value::from(error);
        }
        snapshot
    }

    async fn tool_reply(&self, tab: &str, serial: u64, tool: super::requests::PageTool) -> Value {
        let result = self.page_tool(tab, tool).await;
        let mut snapshot = self.snapshot().await;
        snapshot["toolReply"] = match result {
            Ok(data) => json!({"serial":serial,"data":data}),
            Err(message) => json!({"serial":serial,"error":message}),
        };
        snapshot
    }
    async fn page_tool(&self, tab: &str, tool: super::requests::PageTool) -> Result<Value, String> {
        use super::requests::PageTool;
        self.manager
            .ensure_managed_browser_enabled()
            .map_err(|e| e.message)?;
        self.active_generations(tab).await?;
        match tool {
            PageTool::Hold { held } => self
                .manager
                .set_user_held(tab, held)
                .await
                .map(|_| Value::Null),
            PageTool::Capture => self
                .manager
                .capture_browser_tab_screenshot(tab)
                .await
                .map(|value| json!(value)),
            PageTool::Inspect { x, y } => self
                .manager
                .inspect_browser_tab_element(tab, x, y)
                .await
                .map(|value| json!(value)),
        }
        .map_err(|e| e.message)
    }
}
