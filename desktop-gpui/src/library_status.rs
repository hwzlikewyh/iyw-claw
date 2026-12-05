use super::*;
const POLL_INTERVAL: Duration = Duration::from_secs(5);
const STATUS_BATCH: usize = 10;
impl Library {
    pub(super) fn poll_processing(&mut self, cx: &mut Context<Self>) {
        self.status_poll = None;
        let Some(tree) = &self.tree else { return };
        let ids = self
            .files
            .list
            .iter()
            .filter(|f| matches!(f["docProcessStatus"].as_i64(), Some(1 | 3 | 6)))
            .map(|f| f["fileId"].clone())
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return;
        }
        let input = json!({"scope":tree.scope,"category":self.category,"folderId":self.folder,
            "searchText":self.search.read(cx).value().trim(),"page":self.page});
        let (api, request) = (self.api.clone(), self.request);
        self.status_poll = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(POLL_INTERVAL).await;
            if !view
                .update(cx, |s, _| s.request == request && !s.loading)
                .unwrap_or(false)
            {
                return;
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    for batch in ids.chunks(STATUS_BATCH) {
                        let _: Value = api.call(
                            "knowledge_library_refresh",
                            json!({"input":{"scope":input["scope"],
                        "category":input["category"],"fileIds":batch,"forceRefresh":false}}),
                        )?;
                    }
                    api.call::<Files>("knowledge_library_files", json!({"input":input}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.request != request {
                    return;
                }
                match result {
                    Ok(files) => {
                        s.files = files;
                        s.status_error.clear();
                    }
                    Err(e) => {
                        if s.status_error != e {
                            eprintln!("刷新知识库解析状态失败：{e}");
                        }
                        s.status_error = e;
                    }
                }
                s.poll_processing(cx);
                cx.notify();
            });
        }));
    }
}
