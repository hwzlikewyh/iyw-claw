use super::*;

const MAX_CACHED_PNG: usize = 8 * 1024 * 1024;

#[derive(Clone, PartialEq)]
pub(super) struct Identity {
    path: PathBuf,
    length: u64,
    modified: std::time::SystemTime,
}

impl Identity {
    pub(super) fn unchanged(&self) -> bool {
        std::fs::metadata(&self.path).is_ok_and(|m| {
            m.len() == self.length && m.modified().ok() == Some(self.modified)
        })
    }
}

struct Cached {
    identity: Identity,
    sizes: Vec<[f32; 2]>,
    image: Arc<Image>,
}

// 只缓存最近文档的首页；关闭仍立即回收渲染进程，不保留整本文档图片。
#[derive(Default)]
struct Cache(Option<Cached>);
impl Global for Cache {}

impl Pdf {
    pub(super) fn begin_document(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        self.loading = true;
        cx.spawn(async move |owner, cx| {
            let identity = cx
                .background_executor()
                .spawn(async move {
                    let metadata = std::fs::metadata(&path).ok()?;
                    Some(Identity {
                        path,
                        length: metadata.len(),
                        modified: metadata.modified().ok()?,
                    })
                })
                .await;
            let _ = owner.update(cx, |s, cx| {
                s.identity = identity;
                if !s.restore_cache(cx) {
                    s.request_page(0, cx);
                }
            });
        })
        .detach();
    }

    fn restore_cache(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(cached) = cx
            .try_global::<Cache>()
            .and_then(|c| c.0.as_ref())
            .filter(|c| Some(&c.identity) == self.identity.as_ref())
        else {
            return false;
        };
        self.set_sizes(cached.sizes.clone());
        self.pages = self.sizes.len();
        self.images.insert(0, Ok(cached.image.clone()));
        self.loading = false;
        self.layout.reset(self.pages);
        self.keep = 0..self.pages.min(3);
        self.fill_visible(cx);
        cx.notify();
        true
    }

    pub(super) fn cache_first_page(&self, (index, size): (usize, usize), cx: &mut Context<Self>) {
        if index != 0 || size > MAX_CACHED_PNG || !self.password.read(cx).value().is_empty() {
            return;
        }
        let Some(identity) = self.identity.clone() else {
            return;
        };
        let Some(Ok(image)) = self.images.get(&0) else {
            return;
        };
        cx.set_global(Cache(Some(Cached {
            identity,
            sizes: self.sizes.clone(),
            image: image.clone(),
        })));
    }
}
