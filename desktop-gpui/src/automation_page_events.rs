use super::*;
use std::time::Duration;
use tungstenite::{Error, Message};
impl Workspace {
    pub(crate) fn automation_page_open(&self)->bool{
        self.page_view.as_ref().is_some_and(|(title,_)|title=="定时任务")
    }
    pub(crate) fn refresh_automation_badge(&mut self,cx:&mut Context<Self>){
        self.home.automation_request=self.home.automation_request.wrapping_add(1);
        let seq=self.home.automation_request;
        let account=self.controls.epoch;
        self.run(cx,|api|api.call::<Vec<Value>>("automation_list",json!({})).map(|list|unseen(&list)),
            move|s,result,_|if seq==s.home.automation_request && account==s.controls.epoch && !s.automation_page_open(){
                if let Ok(count)=result {s.home.automation_badge=count;}
            });
    }
}
impl Automations {
    pub(super) fn watch_events(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        self.watch = Some(cx.spawn(async move |owner, cx| {
            let mut connection = None;
            loop {
                let api = api.clone();
                let (socket, changed) = cx
                    .background_executor()
                    .spawn(async move { read_change(api, connection,"automation://changed") })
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
pub(crate) fn read_change(api: Service, connection: Option<Socket>, channel: &str) -> (Option<Socket>, bool) {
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
            event["channel"] == channel || event["channel"] == "__ready__"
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
