use super::*;
use std::{io, time::Instant};

const IDLE: Duration = Duration::from_secs(1);

pub(crate) struct Notice {
    pub channel: String,
    pub payload: Arc<Value>,
}

pub(crate) enum Notifications {
    Socket(Box<WebSocket<TcpStream>>),
    Local {
        runtime: tokio::runtime::Handle,
        receiver: tokio::sync::broadcast::Receiver<iyw_claw_lib::web::event_bridge::WebEvent>,
        ready: bool,
    },
}

impl Service {
    pub(crate) fn notifications(&self) -> Result<Notifications, String> {
        if let Some(host) = &self.host {
            return Ok(Notifications::Local {
                runtime: host.runtime.clone(),
                receiver: host.state.event_broadcaster.subscribe(),
                ready: false,
            });
        }
        let socket = self.notification_socket()?;
        socket.get_ref().set_read_timeout(Some(IDLE)).map_err(|e| e.to_string())?;
        Ok(Notifications::Socket(Box::new(socket)))
    }
}

impl Notifications {
    // 在后台等待匹配的频道。原生订阅直接传递同一个 Arc，其他频道不会触发窗口更新。
    pub(crate) async fn read(&mut self, channels: &[&str]) -> Result<Option<Notice>, ()> {
        self.wait(channels, None).await
    }

    pub(crate) async fn wait(
        &mut self,
        channels: &[&str],
        interval: Option<Duration>,
    ) -> Result<Option<Notice>, ()> {
        match self {
            Self::Socket(socket) => read_socket(socket, channels),
            Self::Local { runtime, receiver, ready } => {
                if !std::mem::replace(ready, true) && channels.contains(&"__ready__") {
                    return Ok(Some(Notice { channel: "__ready__".into(), payload: Arc::default() }));
                }
                let next = async {
                    use tokio::sync::broadcast::error::RecvError;
                    loop {
                        match receiver.recv().await {
                            Ok(event) if channels.contains(&event.channel.as_str()) => {
                                return Ok(Some(Notice { channel: event.channel, payload: event.payload }));
                            }
                            Err(RecvError::Closed) => return Err(()),
                            Ok(_) | Err(RecvError::Lagged(_)) => {}
                        }
                    }
                };
                // 仅群聊需要定时核对正在运行的卡片。其他订阅由消息唤醒，窗口释放即取消。
                let Some(interval) = interval else { return next.await };
                let pending = {
                    let _enter = runtime.enter();
                    tokio::time::timeout(interval, next)
                };
                pending.await.unwrap_or(Ok(None))
            }
        }
    }
}

fn read_socket(socket: &mut WebSocket<TcpStream>, channels: &[&str]) -> Result<Option<Notice>, ()> {
    #[derive(Deserialize)]
    struct WireEvent {
        channel: String,
        #[serde(default)]
        payload: Value,
    }
    let start = Instant::now();
    while start.elapsed() < IDLE {
        match socket.read() {
            Ok(Message::Text(text)) if channels.iter().any(|channel| text.contains(*channel)) => {
                let Ok(event) = serde_json::from_str::<WireEvent>(&text) else { continue };
                if channels.contains(&event.channel.as_str()) {
                    return Ok(Some(Notice { channel: event.channel, payload: Arc::new(event.payload) }));
                }
            }
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) =>
            {
                return Ok(None);
            }
            Ok(Message::Close(_)) | Err(_) => return Err(()),
            Ok(_) => {}
        }
    }
    Ok(None)
}
