use super::*;
use std::time::Duration;
use tungstenite::{Error, Message};
impl Automations {
    pub(super) fn watch_events(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        self.watch = Some(cx.spawn(async move |owner, cx| {
            let mut connection = None;
            loop {
                let api = api.clone();
                let (socket, changed) = cx
                    .background_executor()
                    .spawn(async move { read_change(api, connection) })
                    .await;
                connection = socket;
                if owner
                    .update(cx, |s, cx| {
                        if changed {
                            s.reload(cx)
                        }
                    })
                    .is_err()
                {
                    break;
                }
                if connection.is_none() {
                    cx.background_executor().timer(Duration::from_secs(2)).await;
                }
            }
        }));
    }
}

type Socket = tungstenite::WebSocket<std::net::TcpStream>;
fn read_change(api: Service, connection: Option<Socket>) -> (Option<Socket>, bool) {
    let mut socket = match connection {
        Some(socket) => socket,
        None => match api.notification_socket() {
            Ok(socket) => {
                let _ = socket
                    .get_ref()
                    .set_read_timeout(Some(Duration::from_secs(1)));
                socket
            }
            Err(_) => return (None, false),
        },
    };
    let changed = match socket.read() {
        Ok(Message::Text(text)) => serde_json::from_str::<Value>(&text).is_ok_and(|event| {
            matches!(
                event["channel"].as_str(),
                Some("automation://changed" | "__ready__")
            )
        }),
        Ok(Message::Close(_)) => return (None, false),
        Ok(_) => false,
        Err(Error::Io(e))
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) =>
        {
            false
        }
        Err(_) => return (None, false),
    };
    (Some(socket), changed)
}
