use super::*;

impl Snapshot {
    pub(super) fn legacy_create_conflict(&self) -> bool {
        const LEGACY_ERROR: &str = "The browser operation belongs to an obsolete state generation";
        matches!(self.tabs.as_slice(), [tab] if self.active.as_ref() == Some(&tab.id)
            && tab.url == "about:blank" && tab.title.is_empty())
            && self.error.as_deref() == Some(LEGACY_ERROR)
    }
}

fn blank_tab() -> Tab {
    Tab { id: uuid::Uuid::new_v4().to_string(), url: "about:blank".into(), title: String::new(), generation: 0, host_generation: 0, page_errors: 0 }
}

impl Browser {
    // 旧内核没有宿主接口时，窗口仅管理手动打开的 WebView 标签。
    // 页面、地址栏、导航和持久 profile 复用同一份浏览器实现。
    pub(super) async fn local_tabs(
        commands: async_channel::Receiver<Value>,
        events: &async_channel::Sender<Notice>,
    ) -> Result<(), String> {
        const MAX_TABS: usize = 20;
        let mut tabs = vec![blank_tab()];
        let mut active = Some(tabs[0].id.clone());
        if events.send(Notice::Snapshot(Snapshot { tabs: tabs.clone(), active: active.clone(), error: None, ..Default::default() }))
            .await.is_err() { return Ok(()); }
        while let Ok(command) = commands.recv().await {
            let target = command["tab"].as_str();
            let index = tabs.iter().position(|tab| Some(tab.id.as_str()) == target);
            let mut error = None;
            match command["action"].as_str() {
                Some("create") if tabs.len() < MAX_TABS => {
                    let tab = blank_tab();
                    active = Some(tab.id.clone());
                    tabs.push(tab);
                }
                Some("create") => error = Some(format!("最多可打开 {MAX_TABS} 个标签页")),
                Some("activate") if index.is_some() => active = target.map(str::to_owned),
                Some("close") => {
                    if let Some(i) = index {
                        let closed = tabs.remove(i);
                        if active.as_ref() == Some(&closed.id) {
                            active = tabs.get(i).or_else(|| tabs.last()).map(|t| t.id.clone());
                        }
                    }
                }
                Some("page" | "visible") => continue,
                _ => continue,
            }
            if events
                .send(Notice::Snapshot(Snapshot {
                    tabs: tabs.clone(),
                    active: active.clone(),
                    error,
                    ..Default::default()
                }))
                .await
                .is_err()
            {
                break;
            }
        }
        Ok(())
    }
}
