//! Fusion 的 SSE 注释也是连接活动，在事件解析前计算读取空闲时间。
use std::time::Duration;

use codex_api::Provider;
use codex_http_client::{
    ByteStream, HttpTransport, Request, ReqwestTransport, Response, StreamResponse, TransportError,
};
use futures::{StreamExt, TryStreamExt, future, stream};

pub(super) struct ResponsesTransport {
    inner: ReqwestTransport,
    read_idle: Option<Duration>,
}

impl ResponsesTransport {
    pub(super) fn new(inner: ReqwestTransport, provider: &mut Provider) -> Self {
        // SDK 在解析后的事件上计时，SSE 注释会被过滤。受管流改用下方的读取计时器。
        let read_idle = (provider.name == "iyw-claw")
            .then(|| std::mem::replace(&mut provider.stream_idle_timeout, Duration::MAX));
        Self { inner, read_idle }
    }
}

impl HttpTransport for ResponsesTransport {
    async fn execute(&self, request: Request) -> Result<Response, TransportError> {
        self.inner.execute(request).await
    }

    async fn stream(&self, request: Request) -> Result<StreamResponse, TransportError> {
        let mut response = self.inner.stream(request).await?;
        if let Some(idle) = self.read_idle {
            response.bytes = with_read_timeout(response.bytes, idle);
        }
        Ok(response)
    }
}

fn with_read_timeout(bytes: ByteStream, idle: Duration) -> ByteStream {
    let chunks = bytes.try_filter(|chunk| future::ready(!chunk.is_empty()));
    stream::try_unfold(chunks, move |mut chunks| async move {
        let next = tokio::time::timeout(idle, chunks.try_next())
            .await
            .map_err(|_| {
                TransportError::Network("idle timeout waiting for Responses SSE bytes".into())
            })??;
        Ok(next.map(|chunk| (chunk, chunks)))
    })
    .boxed()
}
