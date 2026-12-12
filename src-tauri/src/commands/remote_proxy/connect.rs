use std::{io, net::SocketAddr, time::Duration};

use futures_util::future::select_ok;
use tokio::{net::TcpStream, time};
use tokio_tungstenite::{
    client_async_tls_with_config,
    tungstenite::{
        error::UrlError,
        handshake::client::{Request, Response},
        Error,
    },
    MaybeTlsStream, WebSocketStream,
};

const ADDRESS_FAMILY_DELAY: Duration = Duration::from_millis(300);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(super) async fn remote_socket(request: Request) -> Result<(Socket, Response), Error> {
    time::timeout(CONNECT_TIMEOUT, connect(request))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "WebSocket handshake timed out"))?
}

async fn connect(request: Request) -> Result<(Socket, Response), Error> {
    let uri = request.uri();
    let default_port = match uri.scheme_str() {
        Some("ws") => 80,
        Some("wss") => 443,
        _ => return Err(Error::Url(UrlError::UnsupportedUrlScheme)),
    };
    let host = uri.host().ok_or(Error::Url(UrlError::NoHostName))?;
    let host = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    let port = uri.port_u16().unwrap_or(default_port);
    let addresses = tokio::net::lookup_host((host, port))
        .await?
        .collect::<Vec<_>>();
    let stream = dial(&addresses).await?;
    client_async_tls_with_config(request, stream, None, None).await
}

async fn dial(addresses: &[SocketAddr]) -> io::Result<TcpStream> {
    let Some(first) = addresses.first() else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no addresses resolved",
        ));
    };
    let (preferred, fallback): (Vec<_>, Vec<_>) = addresses
        .iter()
        .copied()
        .partition(|address| address.is_ipv4() == first.is_ipv4());
    if fallback.is_empty() {
        return TcpStream::connect(preferred.as_slice()).await;
    }

    // WSL 镜像网络下 ::1 可能一直不应答。给首选地址族短暂优先权后尝试另一族。
    let mut preferred = std::pin::pin!(TcpStream::connect(preferred.as_slice()));
    let fallback = std::pin::pin!(TcpStream::connect(fallback.as_slice()));
    tokio::select! {
        biased;
        result = &mut preferred => match result {
            Ok(stream) => Ok(stream),
            Err(_) => fallback.await,
        },
        _ = time::sleep(ADDRESS_FAMILY_DELAY) => {
            select_ok([preferred, fallback]).await.map(|(stream, _)| stream)
        }
    }
}
