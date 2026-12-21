use super::*;
use std::{
    net::{Shutdown, TcpStream},
    time::Duration,
};
use tungstenite::Message;

#[path = "browser_webview_command.rs"]
mod command;

const WAIT_STEP: Duration = Duration::from_millis(60);
const MAX_STEPS: usize = 150;
const GONE: &str = "工作台浏览器已关闭";
type Reply = async_channel::Sender<Result<Value, String>>;

#[derive(Deserialize)]
struct Request {
    request: String,
    tab: String,
    op: String,
    args: Value,
}

enum Event {
    Open(TcpStream),
    Request(Request, Reply),
}

impl Workspace {
    pub(crate) fn bind_browser_agent(&self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let (sender, events) = async_channel::bounded(1);
        let enabled = !crate::display_preferences::Display::browser_hidden(cx);
        let worker = std::thread::Builder::new()
            .name("gpui-webview-agent".into())
            .spawn(move || {
                if let Err(error) = run(api, enabled, sender) {
                    eprintln!("轻量浏览器控制通道已关闭：{error}");
                }
            });
        if worker.is_err() {
            return;
        }
        let task = cx.spawn_in(w, async move |owner, cx| {
            while let Ok(event) = events.recv().await {
                let result = owner.update_in(cx, |s, w, cx| match event {
                    Event::Open(socket) => {
                        cx.on_release(move |_, _| {
                            let _ = socket.shutdown(Shutdown::Both);
                        })
                        .detach();
                    }
                    Event::Request(request, reply) => s.webview_request(request, reply, (w, cx)),
                });
                if result.is_err() {
                    break;
                }
            }
        });
        cx.on_release(move |_, _| drop(task)).detach();
    }

    fn webview_request(
        &mut self,
        request: Request,
        reply: Reply,
        (w, cx): (&mut Window, &mut Context<Self>),
    ) {
        if crate::display_preferences::Display::browser_hidden(cx) {
            let _ = reply.try_send(Err("已关闭内置浏览器".into()));
            return;
        }
        if request.op == "ensure" && self.browser.as_ref().is_none_or(|b| !b.read(cx).opened()) {
            self.toggle_browser(w, cx);
        }
        let Some(browser) = &self.browser else {
            let _ = reply.try_send(Err(GONE.to_owned()));
            return;
        };
        let peer = browser.read(cx).host.owner_of(&request.tab, cx);
        if let Some(target) = peer {
            cx.defer(move |cx| {
                let _ = target.window.update(cx, |_, w, cx| {
                    let _ = target
                        .browser
                        .update(cx, |b, cx| b.handle_request(request, reply, (w, cx)));
                });
            });
        } else {
            browser.update(cx, |b, cx| b.handle_request(request, reply, (w, cx)));
        }
    }
}

impl Browser {
    fn handle_request(
        &mut self,
        request: Request,
        reply: Reply,
        (w, cx): (&mut Window, &mut Context<Self>),
    ) {
        if request.op == "site_restore" {
            if request.args["cookies"].is_array() && !self.disconnected {
                self.site_data = Some(request.args);
                let _ = reply.try_send(Ok(Value::Null));
            } else {
                let _ = reply.try_send(Err(GONE.into()));
            }
            return;
        }
        if request.op == "refresh" {
            self.send(json!({"action":"refresh"}));
            let _ = reply.try_send(Ok(Value::Null));
            return;
        }
        if self.state.full || self.disconnected {
            let _ = reply.try_send(Err(GONE.into()));
            return;
        }
        if request.op == "ensure" && self.initialized && self.current().is_none() {
            self.request_tab();
        }
        if request.op != "ensure" && !self.has_tab(&request.tab) {
            self.send(json!({"action":"refresh"}));
        }
        if request.op != "ensure" && self.has_tab(&request.tab) {
            self.webview_operation(request, reply, (w, cx));
            return;
        }
        self.wait_tab(request, reply, (w, cx));
    }

    fn has_tab(&self, id: &str) -> bool {
        self.state.tabs.iter().any(|t| t.id == id)
    }

    fn wait_tab(
        &mut self,
        request: Request,
        reply: Reply,
        (w, cx): (&mut Window, &mut Context<Self>),
    ) {
        cx.spawn_in(w, async move |browser, cx| {
            let mut job = Some((request, reply));
            for _ in 0..MAX_STEPS {
                cx.background_executor().timer(WAIT_STEP).await;
                let complete = browser
                    .update_in(cx, |s, w, cx| {
                        let Some((req, _)) = &job else { return true };
                        let ensure = req.op == "ensure";
                        if !(s.disconnected
                            || s.state.full
                            || (ensure && s.current().is_some())
                            || s.has_tab(&req.tab))
                        {
                            return false;
                        }
                        let Some((req, reply)) = job.take() else {
                            return true;
                        };
                        if ensure {
                            let _ = reply.try_send(if s.current().is_some() {
                                Ok(Value::Null)
                            } else {
                                Err(GONE.into())
                            });
                        } else {
                            s.webview_operation(req, reply, (w, cx));
                        }
                        true
                    })
                    .unwrap_or(true);
                if complete {
                    break;
                }
            }
        })
        .detach();
    }

    fn webview_operation(
        &mut self,
        request: Request,
        reply: Reply,
        (w, cx): (&mut Window, &mut Context<Self>),
    ) {
        let tab = request.tab.clone();
        if self.state.full || !self.has_tab(&tab) {
            let _ = reply.try_send(Err(GONE.into()));
            return;
        }
        if request.op == "navigate" {
            let url = request.args["url"].as_str().unwrap_or_default().to_owned();
            let result = self.navigate_webview(&tab, &url, (w, cx));
            let _ = reply.try_send(result);
            return;
        }
        if request.op == "state" {
            let _ = reply.try_send(Ok(self.page_state(&tab)));
            return;
        }
        if request.op == "pointer" {
            self.ignore_agent_input(&tab);
        }
        let Some(page) = self.pages.get(&tab) else {
            let _ = reply.try_send(Err("请先打开网页".into()));
            return;
        };
        let epoch = self
            .state
            .tabs
            .iter()
            .find(|t| t.id == tab)
            .map_or(0, |t| t.generation);
        command::dispatch((page.clone(), epoch), request, (reply, cx));
    }

    fn page_state(&self, tab: &str) -> Value {
        let Some(current) = self.state.tabs.iter().find(|t| t.id == tab) else {
            return Value::Null;
        };
        json!({"url":current.url,"title":current.title,"epoch":current.generation,
            "loading":self.pending.contains_key(tab) || self.loading.contains(tab)})
    }

    fn navigate_webview(
        &mut self,
        tab: &str,
        url: &str,
        (w, cx): (&mut Window, &mut Context<Self>),
    ) -> Result<Value, String> {
        if !page::allowed(url) {
            return Err("网页地址无效".into());
        }
        self.open_page(tab, url.to_owned(), (w, cx))?;
        Ok(json!({"url":url}))
    }
}

fn run(
    api: Service,
    visible: bool,
    sender: async_channel::Sender<Event>,
) -> Result<(), &'static str> {
    let Some(mut socket) = api
        .browser_socket("browser_workspace_native")
        .map_err(|_| GONE)?
    else {
        return Ok(());
    };
    let _ = api.call::<Value>("browser_set_visibility", json!({"enabled":visible}));
    let close = socket.get_ref().try_clone().map_err(|_| GONE)?;
    sender.send_blocking(Event::Open(close)).map_err(|_| GONE)?;
    while let Ok(message) = socket.read() {
        let Message::Text(text) = message else {
            if matches!(message, Message::Close(_)) {
                break;
            }
            continue;
        };
        let Ok(request) = serde_json::from_str::<Request>(&text) else {
            return Err("无法解析操作");
        };
        let id = request.request.clone();
        let (reply, result) = async_channel::bounded(1);
        sender
            .send_blocking(Event::Request(request, reply))
            .map_err(|_| GONE)?;
        let value = match result.recv_blocking() {
            Ok(Ok(value)) => json!({"request":id,"value":value}),
            Ok(Err(error)) => json!({"request":id,"error":error}),
            Err(_) => json!({"request":id,"error":GONE}),
        };
        socket
            .send(Message::Text(value.to_string().into()))
            .map_err(|_| GONE)?;
    }
    Ok(())
}
