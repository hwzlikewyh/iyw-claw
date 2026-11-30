use super::*;

impl Browser {
    // 旧内核没有宿主接口时，窗口仅管理手动打开的 WebView 标签。
    // 页面、地址栏、导航和持久 profile 复用同一份浏览器实现。
    pub(super) async fn local_tabs(
        commands: async_channel::Receiver<Value>,
        events: &async_channel::Sender<Notice>,
    ) -> Result<(), String> {
        const MAX_TABS: usize = 20;
        let mut tabs: Vec<Tab> = Vec::new();
        let mut active = None;
        while let Ok(command) = commands.recv().await {
            let target = command["tab"].as_str();
            let index = tabs.iter().position(|tab| Some(tab.id.as_str()) == target);
            let mut error = None;
            match command["action"].as_str() {
                Some("create") if tabs.len() < MAX_TABS => {
                    let id = uuid::Uuid::new_v4().to_string();
                    active = Some(id.clone());
                    tabs.push(Tab {
                        id,
                        url: "about:blank".into(),
                        title: String::new(),
                    });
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
