use super::*;
use std::time::Duration;
impl Login {
    pub(super) fn load_qr(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.loading_qr { return; }
        self.clear_resources(cx);
        self.generation += 1;
        let generation = self.generation;
        self.loading_qr = true;
        self.error.clear();
        let api = self.api.clone();
        let renderer = cx.svg_renderer();
        cx.spawn_in(w, async move |view, cx| {
            let client = api.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let scan: crate::account_data::Scan =
                        client.call("iyw_account_get_wechat_qrcode", json!({}))?;
                    let image = client.account_image(&scan.qrcode_url).and_then(|image| {
                        image
                            .to_image_data(renderer)
                            .map_err(|_| "二维码图片加载失败，请刷新重试".to_owned())
                    });
                    Ok::<_, String>((scan.qr_token, image))
                })
                .await;
            let mut unused = result.as_ref().ok().map(|(token, _)| token.clone());
            let _ = view.update_in(cx, |s, w, cx| {
                if s.generation != generation || s.closing(cx) {
                    return;
                }
                s.loading_qr = false;
                match result {
                    Ok((token, Ok(image))) => {
                        unused = None;
                        s.qr = Some(image);
                        s.scan = Some(token.clone());
                        s.poll(token, w, cx);
                    }
                    Ok((_, Err(error))) | Err(error) => s.error = error,
                }
                cx.notify();
            });
            if let Some(token) = unused {
                cx.background_executor()
                    .spawn(async move {
                        let _ = api.auth("cancel", json!({"qrToken":token}));
                    })
                    .detach();
            }
        })
        .detach();
        cx.notify();
    }

    fn poll(&mut self, token: String, w: &mut Window, cx: &mut Context<Self>) {
        let generation = self.generation;
        let api = self.api.clone();
        self.polling = Some(cx.spawn_in(w, async move |view, cx| loop {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let current = view
                .update_in(cx, |s, w, cx| {
                    (s.generation == generation && !s.closing(cx), w.is_visible())
                })
                .unwrap_or_default();
            if !current.0 {
                break;
            }
            if !current.1 {
                continue;
            }
            let (api, token) = (api.clone(), token.clone());
            let response = cx
                .background_executor()
                .spawn(async move { api.auth("wechat_poll", json!({"qrToken":token})) })
                .await;
            let pending = view
                .update_in(cx, |s, w, cx| {
                    if s.generation != generation || s.closing(cx) {
                        return false;
                    }
                    match response {
                        Ok(data) if data["status"] == "pending" => return true,
                        Ok(data) => s.accept(data, w, cx),
                        Err(error) => s.error = error,
                    }
                    cx.notify();
                    false
                })
                .unwrap_or(false);
            if !pending {
                break;
            }
        }));
    }
}
