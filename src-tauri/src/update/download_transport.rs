//! Fusion 只负责签发下载地址。对象存储的分段请求不携带账号或设备信息。
use super::{desktop::Task, download_policy, state};
use reqwest::{header, Client, Response, Url};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri_plugin_updater::Update;

pub(super) const PREFIX: &str = "https://gateway.iyw.cn/iyw-fusion-api/app-updates/artifacts/";
const RETRY_DELAY: Duration = Duration::from_millis(500);

pub(super) fn is_artifact(url: &str) -> bool {
    url.strip_prefix(PREFIX)
        .and_then(|value| value.strip_suffix("/download"))
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
}

fn object_url(response: &Response) -> Result<Url, String> {
    let url = response
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| Url::parse(value).ok())
        .ok_or("Invalid update object URL")?;
    let host = url.host_str().unwrap_or("");
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
        || !(host == "vol-ai.iywtu.com"
            || (host.ends_with(".volces.com") && host.contains(".tos-")))
    {
        return Err("Untrusted update object URL".into());
    }
    Ok(url)
}

fn client(update: &Update) -> Result<Client, String> {
    let mut builder = Client::builder()
        .timeout(download_policy::TOTAL_TIMEOUT)
        .connect_timeout(download_policy::CONNECT_TIMEOUT)
        .read_timeout(download_policy::READ_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd();
    if update.no_proxy {
        builder = builder.no_proxy();
    } else if let Some(proxy) = &update.proxy {
        builder =
            builder.proxy(reqwest::Proxy::all(proxy.as_str()).map_err(|_| "Invalid update proxy")?);
    }
    builder
        .build()
        .map_err(|_| "Cannot initialize update download".into())
}

pub(super) struct Transfer<'a> {
    client: Client,
    headers: header::HeaderMap,
    task: &'a Task,
    version: &'a str,
    progress: state::ProgressEmitter,
    received: AtomicU64,
    total: u64,
}

impl<'a> Transfer<'a> {
    pub(super) async fn new(
        task: &'a Task,
        update: &'a Update,
        total: u64,
    ) -> Result<Self, String> {
        let mut headers = update.headers.clone();
        headers.remove(header::ACCEPT);
        headers.remove(header::ACCEPT_ENCODING);
        headers.remove(header::RANGE);
        headers.remove(header::IF_RANGE);
        headers.remove("token");
        if let Some(token) = crate::commands::iyw_account::iyw_account_access_token_core(&task.conn)
            .await
            .map_err(|error| error.to_string())?
        {
            let mut value = header::HeaderValue::from_str(token.expose())
                .map_err(|_| "Invalid update authorization header")?;
            value.set_sensitive(true);
            headers.insert("token", value);
        }
        Ok(Self {
            client: client(update)?,
            headers,
            task,
            version: &update.version,
            progress: state::ProgressEmitter::new(task.handle.clone(), task.emitter()),
            received: AtomicU64::new(0),
            total,
        })
    }

    fn build_get(&self, url: &Url, range: Option<(usize, usize)>) -> reqwest::RequestBuilder {
        let mut request = self.client.get(url.clone());
        if is_artifact(url.as_str()) {
            request = request.headers(self.headers.clone());
        }
        request = request
            .header(header::ACCEPT_ENCODING, "identity")
            .header(header::ACCEPT, "application/octet-stream");
        if let Some((first, last)) = range {
            request = request.header(header::RANGE, format!("bytes={first}-{last}"));
        }
        request
    }

    async fn get(&self, url: &Url, range: Option<(usize, usize)>) -> Result<Response, String> {
        let mut result = self.build_get(url, range).send().await;
        let retry = match &result {
            Err(error) => error.is_connect() || error.is_timeout() || error.is_request(),
            Ok(response) => response.status().is_server_error() || response.status() == 408,
        };
        if retry {
            drop(result);
            tracing::debug!(
                segment = range.is_some(),
                "[app-update] retrying transient download failure"
            );
            tokio::time::sleep(RETRY_DELAY).await;
            result = self.build_get(url, range).send().await;
        }
        result.map_err(|error| {
            let reason = if error.is_timeout() {
                "Update download timed out"
            } else {
                "Update download request failed"
            };
            reason.to_owned()
        })
    }

    pub(super) async fn request(
        &self,
        url: &Url,
        range: Option<(usize, usize)>,
    ) -> Result<Response, String> {
        let mut response = self.get(url, range).await?;
        if response.status().is_redirection() && is_artifact(url.as_str()) {
            response = self.get(&object_url(&response)?, range).await?;
        }
        let status = response.status();
        if status.is_redirection()
            || status.is_server_error()
            || (status.is_client_error() && !matches!(status.as_u16(), 400 | 416))
        {
            return Err(format!("Update download HTTP {status}"));
        }
        Ok(response)
    }

    // 同一批的所有分段和向导共用进度，缓存命中不占分母。
    pub(super) fn advance(&self, count: usize) {
        if count == 0 {
            return;
        }
        let previous = self.received.fetch_add(count as u64, Ordering::Relaxed);
        if previous == 0 {
            state::set_download_target(
                &self.task.handle,
                &self.task.emitter(),
                self.version.to_owned(),
            );
        }
        let current = previous + count as u64;
        self.progress.downloading(current, Some(self.total));
        if current == self.total {
            self.progress.verifying();
        }
    }
}
