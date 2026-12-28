use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

impl Usage {
    pub(super) fn load_page(&mut self, cx: &mut Context<Self>) {
        self.page_generation += 1;
        self.page_cancel.store(true, Ordering::Release);
        self.page_cancel = Arc::new(AtomicBool::new(false));
        let cancelled = self.page_cancel.clone();
        let (generation, page_generation) = (self.generation, self.page_generation);
        let summaries = self
            .sessions
            .iter()
            .skip(self.page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .cloned()
            .collect::<Vec<_>>();
        let api = self.api.clone();
        self.page_loading = true;
        self.session_rows.clear();
        cx.spawn(async move |view, cx| {
            let rows = cx
                .background_executor()
                .spawn(async move {
                    let mut result = Vec::new();
                    for summary in summaries {
                        if cancelled.load(Ordering::Acquire) {
                            break;
                        }
                        let id = summary["id"].as_i64().unwrap_or_default() as i32;
                        let loaded = api.session_header(id, (false, false)).and_then(|value| {
                            if value["history_stale"] == true {
                                api.session_header(id, (true, false))
                            } else {
                                Ok(value)
                            }
                        });
                        result.push(match loaded {
                            Ok(mut value) => (
                                value["summary"].take(),
                                Some(crate::session_details::format::history_stats(&value)),
                                None,
                            ),
                            Err(error) => (summary, None, Some(error)),
                        });
                    }
                    result
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation == generation && s.page_generation == page_generation {
                    s.session_rows = rows;
                    s.page_loading = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}
