use super::*;
use std::net::{Shutdown, TcpStream};
use tungstenite::Message;

const HEADER: usize = 48;
const MAX_BYTES: usize = 12 * 1024 * 1024;
const MAX_EDGE: u32 = 4096;
const MAX_HEIGHT: u32 = 2560;
const DISCONNECTED: &str = "完整浏览器画面已断开，请重试。";

pub(super) enum Event {
    Connected(TcpStream),
    Ready(String),
    Frame(Arc<RenderImage>, (u32, u32), async_channel::Sender<()>),
    State(Snapshot),
    Failed(String),
}

pub(super) struct Link {
    pub _task: Task<()>,
    pub socket: Option<TcpStream>,
}

impl Drop for Link {
    fn drop(&mut self) {
        if let Some(socket) = &self.socket {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

type Sender = async_channel::Sender<Event>;
type Socket = tungstenite::WebSocket<TcpStream>;

pub(super) fn reader(api: Service, request: Value, tx: Sender) -> Result<(), String> {
    std::thread::Builder::new()
        .name("gpui-browser-frames".into())
        .spawn(move || {
            if let Err(error) = read(api, request, &tx) {
                let _ = tx.send_blocking(Event::Failed(error));
            }
        })
        .map(|_| ())
        .map_err(|_| "无法启动浏览器画面接收线程".to_string())
}

fn read(api: Service, request: Value, tx: &Sender) -> Result<(), String> {
    let mut socket = api
        .browser_socket("browser_workspace_frames")?
        .ok_or("本机服务不支持完整浏览器画面")?;
    let close = socket.get_ref().try_clone().map_err(|_| DISCONNECTED)?;
    tx.send_blocking(Event::Connected(close))
        .map_err(|_| DISCONNECTED)?;
    socket
        .send(Message::Text(request.to_string().into()))
        .map_err(|_| DISCONNECTED)?;
    while !tx.is_closed() {
        match socket.read().map_err(|_| DISCONNECTED)? {
            Message::Text(text) => metadata(&text, tx)?,
            Message::Binary(data) => present(&data, &mut socket, tx)?,
            Message::Close(_) => return Err(DISCONNECTED.into()),
            _ => {}
        }
    }
    Ok(())
}

fn metadata(text: &str, tx: &Sender) -> Result<(), String> {
    let mut value: Value = serde_json::from_str(text).map_err(|_| DISCONNECTED)?;
    let event = if let Some(id) = value["subscription"].as_str() {
        Event::Ready(id.to_owned())
    } else if let Some(error) = value["error"].as_str() {
        return Err(error.to_owned());
    } else {
        Event::State(serde_json::from_value(value["snapshot"].take()).map_err(|_| DISCONNECTED)?)
    };
    tx.send_blocking(event)
        .map_err(|_| DISCONNECTED.to_string())
}

fn present(data: &[u8], socket: &mut Socket, tx: &Sender) -> Result<(), String> {
    if data.len() <= HEADER
        || data.len() > HEADER + MAX_BYTES
        || !data.starts_with(b"IYWB\x01\x00\x30\x00")
    {
        return Err("完整浏览器画面格式无效".into());
    }
    let seq = u64::from_le_bytes(data[32..40].try_into().unwrap());
    let width = u32::from_le_bytes(data[40..44].try_into().unwrap());
    let height = u32::from_le_bytes(data[44..48].try_into().unwrap());
    if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
        return Err("完整浏览器视口大小无效".into());
    }
    let frame = decode(&data[HEADER..])?;
    let (done, ack) = async_channel::bounded(1);
    tx.send_blocking(Event::Frame(frame, (width, height), done))
        .map_err(|_| DISCONNECTED)?;
    ack.recv_blocking().map_err(|_| DISCONNECTED)?;
    socket
        .send(Message::Text(seq.to_string().into()))
        .map_err(|_| DISCONNECTED.into())
}

fn decode(data: &[u8]) -> Result<Arc<RenderImage>, String> {
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(data), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_HEIGHT);
    limits.max_alloc = Some(u64::from(MAX_EDGE) * u64::from(MAX_HEIGHT) * 8);
    reader.limits(limits);
    let mut rgba = reader
        .decode()
        .map_err(|_| "完整浏览器画面无法解码")?
        .into_rgba8();
    for pixel in rgba.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new(vec![image::Frame::new(rgba)])))
}
