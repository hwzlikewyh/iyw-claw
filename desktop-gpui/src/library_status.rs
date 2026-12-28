use super::*;

const POLL_INTERVAL: Duration = Duration::from_secs(5);
const STATUS_BATCH: usize = 10;

impl Library {
    pub(super) fn poll_processing(&mut self, cx: &mut Context<Self>) {
        self.status_poll = None;
        if !self.visible || self.loading || !self.error.is_empty() {
            return;
        }
        let Some(tree) = self.tree.as_ref() else { return };
        let ids: Vec<_> = self.files.list.iter()
            .filter(|file| matches!(file["docProcessStatus"].as_i64(), Some(1 | 3 | 6)))
            .filter_map(|file| file["fileId"].as_str())
            .collect();
        if ids.is_empty() {
            return;
        }
        let start = self.poll_offset % ids.len();
        let end = (start + STATUS_BATCH).min(ids.len());
        self.poll_offset = end % ids.len();
        let input = json!({
            "scope": tree.scope, "category": self.category,
            "fileIds": &ids[start..end], "forceRefresh": false,
        });
        let (api, request) = (self.api.clone(), self.request);
        self.status_poll = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(POLL_INTERVAL).await;
            let active = view.update(cx, |s, _| s.visible && s.request == request && !s.loading);
            if !active.unwrap_or(false) {
                return;
            }
            let result = api.read_async::<Value>(
                cx.background_executor(), "knowledge_library_refresh", json!({"input":input}),
            ).await;
            let _ = view.update(cx, |s, cx| {
                if s.request != request || !s.visible {
                    return;
                }
                if s.merge_status(result) {
                    cx.notify();
                }
                s.poll_processing(cx);
            });
        }));
    }

    fn merge_status(&mut self, result: Result<Value, String>) -> bool {
        let data = match result {
            Ok(data) => data,
            Err(message) => {
                let changed = self.status_error != message;
                self.status_error = message;
                return changed;
            }
        };
        let mut changed = !self.status_error.is_empty();
        self.status_error.clear();
        for update in data["list"].as_array().into_iter().flatten() {
            let Some(id) = update["fileId"].as_str() else { continue };
            let Some(file) = self.files.list.iter_mut().find(|file| file["fileId"] == id) else {
                continue;
            };
            for field in ["docProcessStatus", "docProcessMessage"] {
                if let Some(next) = update.get(field).filter(|next| file[field] != **next) {
                    file[field] = next.clone();
                    changed = true;
                }
            }
        }
        changed
    }
}
