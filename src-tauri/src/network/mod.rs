pub mod proxy;

use std::time::{Duration, Instant};

use reqwest::{RequestBuilder, Response};

const READ_BACKOFF: [Duration; 2] = [Duration::from_millis(250), Duration::from_secs(1)];

// 仅用于只读查询和按摘要校验的文件元数据。不能用于计费、模型生成或文件正文上传。
pub(crate) async fn send_metadata_request(
    mut request: RequestBuilder,
    budget: Duration,
    still_current: impl Fn() -> bool,
) -> Result<Response, reqwest::Error> {
    let started = Instant::now();
    for delay in READ_BACKOFF {
        let retry = request.try_clone();
        let result = request
            .timeout(budget.saturating_sub(started.elapsed()))
            .send()
            .await;
        let Some(next) = retry else { return result };
        if !transient_read(&result) || budget.saturating_sub(started.elapsed()) <= delay {
            return result;
        }
        tokio::time::sleep(delay).await;
        if started.elapsed() >= budget || !still_current() {
            return result;
        }
        request = next;
    }
    request
        .timeout(budget.saturating_sub(started.elapsed()))
        .send()
        .await
}

fn transient_read(result: &Result<Response, reqwest::Error>) -> bool {
    match result {
        Ok(response) => {
            matches!(response.status().as_u16(), 502..=504)
                && !response
                    .headers()
                    .contains_key(reqwest::header::RETRY_AFTER)
                && !response
                    .headers()
                    .get("x-should-retry")
                    .is_some_and(|value| value == "false")
        }
        Err(error) => error.is_connect() || error.is_timeout() || connection_reset(error),
    }
}

fn connection_reset(error: &reqwest::Error) -> bool {
    use std::error::Error;
    let mut cause = error.source();
    while let Some(error) = cause {
        if let Some(io) = error.downcast_ref::<std::io::Error>() {
            return io.kind() == std::io::ErrorKind::ConnectionReset;
        }
        cause = error.source();
    }
    false
}
