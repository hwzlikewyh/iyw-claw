use super::*;
use async_channel::Receiver;
use std::time::Duration;

type ViewResult = Result<WebView, String>;
const HOVER_DELAY: Duration = Duration::from_millis(120);
const IDLE_LIMIT: Duration = Duration::from_secs(4);

#[derive(Default)]
pub(crate) struct MarketWarmup {
    delay: Option<Task<()>>,
    expiry: Option<Task<()>>,
    blank: Option<Receiver<ViewResult>>,
}

impl MarketWarmup {
    pub(super) fn take(&mut self) -> Option<Receiver<ViewResult>> {
        self.delay.take();
        self.expiry.take();
        self.blank.take()
    }
}

impl Workspace {
    pub(super) fn market_hover(&mut self, over: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.market_warmup.delay.take();
        if !over || !w.is_visible() || self.market_warmup.blank.is_some() {
            return;
        }
        self.market_warmup.delay = Some(cx.spawn_in(w, async move |owner, cx| {
            cx.background_executor().timer(HOVER_DELAY).await;
            let _ = owner.update_in(cx, |s, w, cx| s.prepare_market(w, cx));
        }));
    }

    fn prepare_market(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = &self.api else { return };
        let Ok(builder) = api.panel_builder("about:blank", cx) else { return };
        let (tx, rx) = async_channel::bounded(1);
        self.market_warmup.blank = Some(rx);
        // 只提前创建隐藏控件。只有点击后才导航到市场并触发账户和目录请求。
        crate::web_mount::mount(builder.with_visible(false).with_focused(false), w, cx, move |result, _, _| {
            let _ = tx.try_send(result);
        });
        self.market_warmup.expiry = Some(cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(IDLE_LIMIT).await;
            let _ = owner.update(cx, |s, _| { s.market_warmup.blank.take(); });
        }));
    }
}
