use super::*;
use std::net::{SocketAddr, TcpStream};
use tungstenite::{client::IntoClientRequest, protocol::WebSocketConfig, Message, WebSocket};

#[path = "service_notifications.rs"]
mod notifications;
pub(crate) use notifications::Notifications;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const READ_TIMEOUT: Duration = Duration::from_millis(100);
const FRAME_LIMIT: usize = 16 * 1024 * 1024;
const BATCH_LIMIT: usize = 64;

#[path = "service_subscription.rs"]
mod subscription;

enum Source {
    Socket(Box<WebSocket<TcpStream>>),
    Local(Box<subscription::Subscription>),
}

impl Source {
    fn set_nonblocking(&self, enabled: bool) -> std::io::Result<()> {
        match self {
            Self::Socket(socket) => socket.get_ref().set_nonblocking(enabled),
            Self::Local(_) => Ok(()),
        }
    }
}

pub(crate) struct Events {
    source: Source,
    subscription: String,
    pending_error: Option<String>,
}
impl Service {
    fn notification_socket(&self) -> Result<WebSocket<TcpStream>, String> {
        let url = url::Url::parse(&self.origin).map_err(|_| "本机服务地址无效")?;
        let port = url.port().ok_or("本机服务端口缺失")?;
        let endpoint = SocketAddr::from(([127, 0, 0, 1], port));
        let stream = TcpStream::connect_timeout(&endpoint, CONNECT_TIMEOUT)
            .map_err(|_| "无法连接本机实时通道")?;
        stream
            .set_read_timeout(Some(CONNECT_TIMEOUT))
            .map_err(|e| e.to_string())?;
        stream
            .set_write_timeout(Some(CONNECT_TIMEOUT))
            .map_err(|e| e.to_string())?;
        stream.set_nodelay(true).map_err(|e| e.to_string())?;
        let mut request = format!("ws://127.0.0.1:{port}/ws/events")
            .into_client_request()
            .map_err(|_| "实时连接请求无效")?;
        request.headers_mut().insert(
            "Authorization",
            format!("Bearer {}", self.token)
                .parse()
                .map_err(|_| "实时连接凭据无效")?,
        );
        request
            .headers_mut()
            .insert("Sec-WebSocket-Protocol", "iyw-claw-events".parse().unwrap());
        let config = WebSocketConfig::default()
            .read_buffer_size(8192)
            .write_buffer_size(0)
            .max_write_buffer_size(FRAME_LIMIT)
            .max_message_size(Some(FRAME_LIMIT))
            .max_frame_size(Some(FRAME_LIMIT));
        let (mut socket, _) =
            tungstenite::client::client_with_config(request, stream, Some(config))
                .map_err(|_| "本机实时通道握手失败")?;
        socket
            .get_mut()
            .set_read_timeout(Some(READ_TIMEOUT))
            .map_err(|e| e.to_string())?;
        Ok(socket)
    }
    pub(crate) fn event_stream(
        &self,
        connection: &str,
        since: Option<u64>,
    ) -> Result<Events, String> {
        let subscription = uuid::Uuid::new_v4().to_string();
        if let Some(host) = &self.host {
            let stream = subscription::Subscription::attach(host, (&subscription, connection), since)?;
            return Ok(Events {
                source: Source::Local(Box::new(stream)),
                subscription,
                pending_error: None,
            });
        }
        let mut socket = self.notification_socket()?;
        socket
            .send(Message::Text(
                json!({"action":"attach","subscription_id":subscription,
            "connection_id":connection,"since_seq":since})
                .to_string()
                .into(),
            ))
            .map_err(|_| "订阅会话实时输出失败")?;
        Ok(Events {
            source: Source::Socket(Box::new(socket)),
            subscription,
            pending_error: None,
        })
    }
}
impl Events {
    /// 一次读取最多一帧预算的数据；仅在有输出时唤醒 UI，不积累无界队列。
    pub(crate) async fn read_batch(&mut self) -> Result<Vec<Value>, String> {
        self.read_for(Duration::from_millis(16)).await
    }

    pub(crate) async fn read_for(&mut self, interval: Duration) -> Result<Vec<Value>, String> {
        if let Some(error) = self.pending_error.take() {
            return Err(error);
        }
        if let Source::Local(source) = &mut self.source {
            if !source.wait(&self.subscription).await? {
                return Ok(Vec::new());
            }
        }
        let mut frames = Vec::new();
        let mut bytes = 0;
        let mut draining = false;
        let started = std::time::Instant::now();
        for _ in 0..BATCH_LIMIT {
            match self.read_frame(&mut frames, &mut bytes) {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => {
                    self.pending_error = Some(error);
                    break;
                }
            }
            if bytes >= FRAME_LIMIT || started.elapsed() >= interval {
                break;
            }
            if !draining {
                if let Err(error) = self.source.set_nonblocking(true) {
                    self.pending_error = Some(error.to_string());
                    break;
                }
                draining = true;
            }
        }
        if draining {
            if let Err(error) = self.source.set_nonblocking(false) {
                self.pending_error.get_or_insert_with(|| error.to_string());
            }
        }
        // 先交付本批已收到的完成事件，下一批再通知断线或解析失败。
        if frames.is_empty() {
            if let Some(error) = self.pending_error.take() {
                return Err(error);
            }
        }
        Ok(frames)
    }

    fn read_frame(&mut self, frames: &mut Vec<Value>, bytes: &mut usize) -> Result<bool, String> {
        let socket = match &mut self.source {
            Source::Socket(socket) => socket,
            Source::Local(source) => {
                let Some((frame, length)) = source.next(&self.subscription)? else { return Ok(false) };
                *bytes += length;
                frames.push(frame);
                return Ok(true);
            }
        };
        match socket.read() {
            Ok(Message::Text(text)) => {
                *bytes += text.len();
                let value: Value = serde_json::from_str(&text).map_err(|_| "实时事件格式无效")?;
                if value["subscription_id"] == self.subscription {
                    frames.push(value);
                }
            }
            Ok(Message::Close(_)) => return Err("实时通道已关闭".into()),
            Ok(Message::Ping(_)) => {
                socket.flush().map_err(|_| "实时心跳失败")?;
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(false)
            }
            Err(_) => return Err("实时通道读取失败".into()),
        }
        Ok(true)
    }
}
