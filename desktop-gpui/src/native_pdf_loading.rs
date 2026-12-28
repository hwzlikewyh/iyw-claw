use super::*;
use std::time::Duration;

// 连翻时复用同一渲染进程。停留阅读时保留已生成的页图，尽快释放渲染器。
const RENDERER_IDLE: Duration = Duration::from_secs(4);

impl Pdf {
    pub(super) fn request_page(&mut self, page: usize, cx: &mut Context<Self>) {
        if !self.window_visible || self.jobs.contains_key(&page) || self.jobs.len() >= MAX_WORKERS {
            return;
        }
        self.idle_release.take();
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs.insert(page, cancel.clone());
        let metadata = self.pages == 0;
        self.loading = metadata;
        if metadata {
            self.error = None;
        }
        let (path, password) = (
            self.path.clone(),
            self.password.read(cx).value().to_string(),
        );
        let renderer = self.renderer.clone();
        let identity = self.identity.clone();
        cx.spawn(async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    renderer.render(
                        (&path, identity.as_ref()),
                        (page, &password, metadata),
                        cancel,
                    )
                })
                .await;
            let _ = owner.update(cx, |s, cx| s.finish_page(page, result, cx));
        })
        .detach();
        cx.notify();
    }

    fn finish_page(
        &mut self,
        page: usize,
        result: Result<render::Page, String>,
        cx: &mut Context<Self>,
    ) {
        let cancelled = self
            .jobs
            .remove(&page)
            .is_some_and(|flag| flag.load(Ordering::Relaxed));
        if !self.window_visible {
            self.loading = false;
            return;
        }
        if !cancelled {
            self.accept_page(page, result, cx);
        } else if self.pages == 0 {
            self.request_page(0, cx);
            return;
        }
        self.fill_visible(cx);
        if self.jobs.is_empty() {
            self.release_after_idle(cx);
        }
        cx.notify();
    }

    pub(super) fn set_window_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.window_visible == visible {
            return;
        }
        self.window_visible = visible;
        if visible {
            if self.pages == 0 && !self.loading && self.error.is_none() && self.jobs.is_empty() {
                self.request_page(0, cx);
            } else {
                self.fill_visible(cx);
            }
        } else {
            self.idle_release = None;
            self.forget_cache(cx);
            for cancel in self.jobs.values() {
                cancel.store(true, Ordering::Relaxed);
            }
            self.release_decoded_pages(cx);
            self.renderer.shutdown();
            self.renderer = Default::default();
        }
        cx.notify();
    }

    fn release_decoded_pages(&mut self, cx: &mut App) {
        // 优先保留当前页，附近已有的压缩页图共享同一个小预算。切回同一页无需重启渲染器。
        let mut cached = std::mem::take(&mut self.images)
            .into_iter()
            .collect::<Vec<_>>();
        cached.sort_by_key(|(index, _)| index.abs_diff(self.page));
        let mut remaining = cache::MAX_CACHED_PNG;
        for (index, result) in cached {
            let Ok(image) = result else { continue };
            image.clone().remove_asset(cx);
            if let Some(next) = remaining.checked_sub(image.bytes().len()) {
                self.images.insert(index, Ok(image));
                remaining = next;
            }
        }
    }

    fn release_after_idle(&mut self, cx: &mut Context<Self>) {
        self.idle_release = Some(cx.spawn(async |view, cx| {
            cx.background_executor().timer(RENDERER_IDLE).await;
            let _ = view.update(cx, |pdf, _| {
                // 页图和阅读位置由 Pdf 持有；旧 Renderer 的 Drop 在后台回收子进程。
                drop(std::mem::take(&mut pdf.renderer));
            });
        }));
    }

    fn accept_page(
        &mut self,
        index: usize,
        result: Result<render::Page, String>,
        cx: &mut Context<Self>,
    ) {
        self.loading = false;
        match result {
            Ok(page) => {
                let size = page.png.len();
                if self.pages == 0 {
                    self.pages = page.pages;
                    self.set_sizes(page.sizes);
                    self.layout.reset(self.pages);
                    self.keep = 0..self.pages.min(2);
                }
                if self.keep.contains(&index) {
                    self.images.insert(
                        index,
                        Ok(Arc::new(Image::from_bytes(ImageFormat::Png, page.png))),
                    );
                }
                self.cache_first_page((index, size), cx);
            }
            Err(error) if self.pages == 0 => self.error = Some(error),
            Err(error) if self.keep.contains(&index) => {
                self.images.insert(index, Err(error));
            }
            Err(_) => {}
        }
    }

    pub(super) fn fill_visible(&mut self, cx: &mut Context<Self>) {
        if !self.window_visible || self.pages == 0 {
            return;
        }
        self.images.retain(|page, image| {
            if self.keep.contains(page) {
                return true;
            }
            if let Ok(image) = image {
                image.clone().remove_asset(cx);
            }
            false
        });
        for (page, cancel) in &self.jobs {
            if !self.keep.contains(page) {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        let mut missing: Vec<_> = self
            .keep
            .clone()
            .filter(|page| !self.images.contains_key(page) && !self.jobs.contains_key(page))
            .collect();
        missing.sort_by_key(|page| (page.abs_diff(self.page), *page < self.page));
        for page in missing
            .into_iter()
            .take(MAX_WORKERS.saturating_sub(self.jobs.len()))
        {
            self.request_page(page, cx);
        }
    }

    pub(super) fn scrolled(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.pages == 0 {
            return;
        }
        let top = self.layout.logical_scroll_top();
        let start = top.item_ix.min(self.pages - 1);
        let height = f32::from(self.layout.viewport_bounds().size.height);
        let remaining = self.page_size(start).1 + PAGE_GAP - f32::from(top.offset_in_item);
        let mut end = start + 1;
        let mut extent = remaining;
        while end < self.pages && extent < height {
            extent += self.page_size(end).1 + PAGE_GAP;
            end += 1;
        }
        let next_visible =
            (height - remaining).min(self.page_size((start + 1).min(self.pages - 1)).1);
        let page = if end > start + 1 && remaining < next_visible {
            start + 1
        } else {
            start
        };
        let keep = start.saturating_sub(1)..(end + 1).min(self.pages);
        if self.page == page && self.keep == keep {
            return;
        }
        if self.page != page {
            self.set_current(page, w, cx);
        }
        self.keep = keep;
        self.fill_visible(cx);
        cx.notify();
    }
}
