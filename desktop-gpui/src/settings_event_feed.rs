use super::*;
use serde_json::Value;
use tungstenite::{Error, Message};

pub(super) type Socket = tungstenite::WebSocket<std::net::TcpStream>;
#[derive(Default)]
pub(crate) struct Feed {
    pub value: Value,
    pub logs: Vec<String>,
    pub percent: u32,
    watch: Option<Task<()>>,
    closed: bool,
}
impl Feed {
    pub(crate) async fn connect_progress(feed:&Entity<Self>, api:&Service,channel:String,cx:&mut AsyncApp) {
        let client=api.clone();
        let socket=cx.background_executor().spawn(async move {client.notification_socket().ok()}).await;
        let _=feed.update(cx,|s,cx|s.start_channel(socket,(channel,None),cx));
    }
    pub(super) async fn connect(
        feed: &Entity<Self>,
        api: &Service,
        filter: (&'static str, Option<String>),
        cx: &mut AsyncApp,
    ) {
        let api = api.clone();
        let socket = cx
            .background_executor()
            .spawn(async move { api.notification_socket().ok() })
            .await;
        let _ = feed.update(cx, |s, cx| s.start(socket, filter, cx));
    }
    pub(super) fn start(
        &mut self,
        socket: Option<Socket>,
        filter: (&'static str, Option<String>),
        cx: &mut Context<Self>,
    ) {
        self.start_channel(socket,(filter.0.to_owned(),filter.1),cx)
    }
    fn start_channel(&mut self,socket:Option<Socket>,filter:(String,Option<String>),cx:&mut Context<Self>){
        if self.closed {
            return;
        }
        self.watch = None;
        self.value = Value::Null;
        self.logs.clear();
        self.percent = 0;
        let Some(mut socket) = socket else { return };
        let _ = socket
            .get_mut()
            .set_read_timeout(Some(Duration::from_secs(1)));
        let (channel, task) = filter;
        self.watch = Some(cx.spawn(async move |view, cx| loop {
            let name=channel.clone();
            let (next, event, alive) = cx
                .background_executor()
                .spawn(async move { read(socket, &name) })
                .await;
            socket = next;
            if !alive {
                break;
            }
            if let Some(value) = event {
                if task.as_ref().is_some_and(|id| value["task_id"] != *id) {
                    continue;
                }
                let complete = matches!(value["kind"].as_str(), Some("completed" | "failed"));
                if view
                    .update(cx, |s, cx| {
                        s.apply(value);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                if complete {
                    break;
                }
            } else if view.upgrade().is_none() {
                break;
            }
        }));
        cx.notify();
    }
    pub(crate) fn stop(&mut self, cx: &mut Context<Self>) {
        self.watch = None;
        cx.notify();
    }
    pub(super) fn release(&mut self) {
        self.closed = true;
        self.watch = None;
        self.logs.clear();
        self.value = Value::Null;
    }
    fn apply(&mut self, value: Value) {
        match value["kind"].as_str() {
            Some("log" | "completed") => self
                .logs
                .push(value["payload"].as_str().unwrap_or_default().into()),
            Some("failed") => self.logs.push(format!(
                "ERROR: {}",
                value["payload"].as_str().unwrap_or_default()
            )),
            Some("progress") => {
                self.percent = value["payload"]
                    .as_str()
                    .and_then(|p| p.parse::<u32>().ok())
                    .unwrap_or(0)
                    .min(100)
            }
            _ => {}
        }
        self.value = value;
    }
}
fn read(mut socket: Socket, channel: &str) -> (Socket, Option<Value>, bool) {
    match socket.read() {
        Ok(Message::Text(text)) => {
            let value = serde_json::from_str::<Value>(&text)
                .ok()
                .filter(|v| v["channel"] == channel)
                .map(|v| v["payload"].clone());
            (socket, value, true)
        }
        Ok(Message::Close(_)) => (socket, None, false),
        Ok(_) => (socket, None, true),
        Err(Error::Io(e))
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            (socket, None, true)
        }
        Err(_) => (socket, None, false),
    }
}
