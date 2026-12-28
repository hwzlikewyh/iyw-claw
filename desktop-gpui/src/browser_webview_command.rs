use super::*;

const INTERRUPTED: &str = "网页操作已中断，请重试";
const SNAPSHOT_STALE: &str = "STALE_REF: 页面已更改，请重新读取";
const WORLD_NAME: &str = "iyw-browser-agent";

pub(super) fn dispatch(
    (page, epoch): (Entity<WebView>, u64),
    request: Request,
    (reply, cx): (Reply, &mut Context<Browser>),
) {
    let browser = cx.weak_entity();
    cx.spawn(async move |_, cx| {
        let target = Target {
            page: page.downgrade(),
            browser,
            tab: request.tab,
            epoch,
        };
        let result = target.execute(&request.op, request.args, cx).await;
        let _ = reply.try_send(result);
    })
    .detach();
}

struct Target {
    page: WeakEntity<WebView>,
    browser: WeakEntity<Browser>,
    tab: String,
    epoch: u64,
}

impl Target {
    async fn execute(&self, op: &str, args: Value, cx: &mut AsyncApp) -> Result<Value, String> {
        match op {
            "eval" => self.evaluate(&args, cx).await,
            "pointer" => self.pointer(&args, cx).await,
            "capture" => {
                self.call("Page.captureScreenshot", json!({"format":"png"}), cx)
                    .await
            }
            "back" | "forward" | "reload" => self.history(op, cx),
            "cookies" => self.cookies(&args, cx).await,
            "site_snapshot" => self.call("Storage.getCookies", json!({}), cx).await,
            _ => Err("轻量浏览器不支持此操作".into()),
        }
    }

    #[cfg(not(windows))]
    async fn call(
        &self,
        _method: &'static str,
        _params: Value,
        _cx: &mut AsyncApp,
    ) -> Result<Value, String> {
        Err("当前系统的轻量浏览器不支持此操作，请在浏览器设置中切换到完整内核。".into())
    }

    #[cfg(windows)]
    async fn call(
        &self,
        method: &'static str,
        params: Value,
        cx: &mut AsyncApp,
    ) -> Result<Value, String> {
        if !self
            .browser
            .update(cx, |b, _| {
                b.state
                    .tabs
                    .iter()
                    .any(|t| t.id == self.tab && t.generation == self.epoch)
            })
            .unwrap_or(false)
        {
            return Err(SNAPSHOT_STALE.into());
        }
        let (tx, rx) = async_channel::bounded(1);
        self.page
            .update(cx, |view, _| {
                view.raw()
                    .call_devtools_protocol(method, &params.to_string(), move |data| {
                        let _ = tx.try_send(data);
                    })
            })
            .map_err(|_| GONE)?
            .map_err(|_| INTERRUPTED)?;
        let data = rx
            .recv()
            .await
            .map_err(|_| INTERRUPTED)?
            .ok_or(INTERRUPTED)?;
        serde_json::from_str(&data).map_err(|_| INTERRUPTED.into())
    }

    async fn evaluate(&self, args: &Value, cx: &mut AsyncApp) -> Result<Value, String> {
        let expression = args["expression"].as_str().ok_or(INTERRUPTED)?;
        let tree = self.call("Page.getFrameTree", json!({}), cx).await?;
        let id = tree["frameTree"]["frame"]["id"]
            .as_str()
            .ok_or(INTERRUPTED)?;
        let params = json!({"frameId":id, "worldName":WORLD_NAME});
        let context = self.call("Page.createIsolatedWorld", params, cx).await?;
        let context_id = context["executionContextId"].as_i64().ok_or(INTERRUPTED)?;
        let params = json!({"expression":expression,"contextId":context_id,
            "returnByValue":true,"awaitPromise":true});
        let mut value = self.call("Runtime.evaluate", params, cx).await?;
        if value.get("exceptionDetails").is_some() {
            if value["exceptionDetails"]["exception"]["description"]
                .as_str()
                .is_some_and(|d| d.contains("STALE_REF"))
            {
                return Err(SNAPSHOT_STALE.into());
            }
            return Err(INTERRUPTED.into());
        }
        Ok(value["result"]["value"].take())
    }

    async fn pointer(&self, args: &Value, cx: &mut AsyncApp) -> Result<Value, String> {
        if args["epoch"] != format!("{}.{}", self.tab, self.epoch) {
            return Err(SNAPSHOT_STALE.into());
        }
        let x = args["x"].as_f64().filter(|x| *x >= 0.).ok_or(INTERRUPTED)?;
        let y = args["y"].as_f64().filter(|y| *y >= 0.).ok_or(INTERRUPTED)?;
        self.call(
            "Input.dispatchMouseEvent",
            json!({"type":"mouseMoved","x":x,"y":y}),
            cx,
        )
        .await?;
        if args["move"] != true {
            for click in 1..=args["count"].as_u64().unwrap_or(1).clamp(1, 2) {
                for (kind, buttons) in [("mousePressed", 1), ("mouseReleased", 0)] {
                    let params = json!({"type":kind,"x":x,"y":y,"button":"left","buttons":buttons,"clickCount":click});
                    self.call("Input.dispatchMouseEvent", params, cx).await?;
                }
            }
        }
        Ok(json!({"fidelity":"trusted"}))
    }

    fn history(&self, op: &str, cx: &mut AsyncApp) -> Result<Value, String> {
        self.page
            .update(cx, |page, _| match op {
                "back" => page.back().map_err(|_| INTERRUPTED),
                "forward" => page.forward().map_err(|_| INTERRUPTED),
                _ => page.raw().reload().map_err(|_| INTERRUPTED),
            })
            .map_err(|_| GONE)??;
        Ok(Value::Null)
    }

    async fn cookies(&self, values: &Value, cx: &mut AsyncApp) -> Result<Value, String> {
        let args = values["args"].as_array().ok_or(INTERRUPTED)?;
        let url = self
            .page
            .update(cx, |page, _| page.raw().url())
            .map_err(|_| GONE)?
            .map_err(|_| GONE)?;
        let parsed = url::Url::parse(&url).map_err(|_| INTERRUPTED)?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("请先打开网站".into());
        }
        match args.get(1).and_then(Value::as_str).unwrap_or("get") {
            "get" => {
                self.call("Network.getCookies", json!({"urls":[url]}), cx)
                    .await
            }
            "set" => {
                let name = args.get(2).and_then(Value::as_str).ok_or(INTERRUPTED)?;
                let value = args.get(3).and_then(Value::as_str).ok_or(INTERRUPTED)?;
                self.call(
                    "Network.setCookie",
                    json!({"name":name,"value":value,"url":url,"path":"/"}),
                    cx,
                )
                .await
            }
            _ => Err("轻量浏览器仅支持操作当前网站的数据".into()),
        }
    }
}
