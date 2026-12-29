//! 与安装向导一致，大包三路并发。三段直接写入同一块内存的互斥区间。
use super::download_policy::{self, HARD_MAX_BYTES, TOTAL_TIMEOUT};
use super::download_transport::{is_artifact, Transfer};
use reqwest::{header, Response, StatusCode, Url};
use std::sync::atomic::{AtomicUsize, Ordering};

const PARALLEL_THRESHOLD: usize = 16 * 1024 * 1024;
const PARTS: usize = 3;
const ATTEMPTS: usize = 2;

pub(super) async fn download(
    transfer: &Transfer<'_>,
    url: &str,
    size: u64,
) -> Result<Vec<u8>, String> {
    download_policy::validate_size(size, HARD_MAX_BYTES)?;
    if !is_artifact(url) {
        return Err("Invalid Fusion update artifact URL".into());
    }
    let url = Url::parse(url).map_err(|_| "Invalid update URL")?;
    tokio::time::timeout(TOTAL_TIMEOUT, receive(transfer, &url, size as usize))
        .await
        .map_err(|_| "Update download timed out")?
}

async fn receive(transfer: &Transfer<'_>, url: &Url, size: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(size)
        .map_err(|_| "Insufficient memory for update download")?;
    bytes.resize(size, 0);
    // 首个 GET 直接请求第一段，服务端忽略 Range 返回整包就沿用该响应。
    let range = (size >= PARALLEL_THRESHOLD).then(|| (0, size / PARTS - 1));
    let response = transfer.request(url, range).await?;
    let file = FileDownload {
        transfer,
        url: response.url().clone(),
        size,
        received: AtomicUsize::new(0),
    };
    if range.is_none() || response.status() == StatusCode::OK {
        file.full(response, &mut bytes).await?;
        return Ok(bytes);
    }
    match file.parallel(response, &mut bytes).await {
        Ok(()) => Ok(bytes),
        Err(Failure::Stop(error)) => Err(error),
        Err(Failure::Sequential) => {
            tracing::warn!(
                size,
                "[app-update] range download unavailable, using a single request"
            );
            let full = transfer.request(&file.url, None).await?;
            file.full(full, &mut bytes).await?;
            Ok(bytes)
        }
    }
}

enum Failure {
    Sequential,
    Stop(String),
}

struct FileDownload<'a, 'b> {
    transfer: &'a Transfer<'b>,
    url: Url,
    size: usize,
    received: AtomicUsize,
}

fn header_value(response: &Response, key: header::HeaderName) -> Option<&str> {
    response.headers().get(key)?.to_str().ok()
}

fn matches_body(response: &Response, size: usize) -> bool {
    let encoded = response.headers().get(header::CONTENT_ENCODING);
    encoded.is_none_or(|value| value.as_bytes().eq_ignore_ascii_case(b"identity"))
        && response
            .content_length()
            .is_none_or(|length| length == size as u64)
}

impl FileDownload<'_, '_> {
    async fn parallel(&self, response: Response, bytes: &mut [u8]) -> Result<(), Failure> {
        let middle = self.size / PARTS;
        let last = self.size * (PARTS - 1) / PARTS;
        self.validate_part(&response, (0, middle - 1))?;
        let (left, remaining) = bytes.split_at_mut(middle);
        let (center, right) = remaining.split_at_mut(last - middle);
        tracing::info!(
            size = self.size,
            parts = PARTS,
            "[app-update] downloading signed package in parallel"
        );
        tokio::try_join!(
            self.part((0, left), Some(response)),
            self.part((middle, center), None),
            self.part((last, right), None),
        )?;
        Ok(())
    }

    fn validate_part(&self, response: &Response, range: (usize, usize)) -> Result<(), Failure> {
        let status = response.status();
        let (first, last) = range;
        let expected = format!("bytes {first}-{last}/{}", self.size);
        if status != StatusCode::PARTIAL_CONTENT
            || header_value(response, header::CONTENT_RANGE) != Some(expected.as_str())
            || !matches_body(response, last - first + 1)
        {
            return Err(Failure::Sequential);
        }
        Ok(())
    }

    async fn part(
        &self,
        part: (usize, &mut [u8]),
        mut first: Option<Response>,
    ) -> Result<(), Failure> {
        let (offset, output) = part;
        let mut written = 0;
        for _ in 0..ATTEMPTS {
            let range = (offset + written, offset + output.len() - 1);
            let response = match first.take() {
                Some(response) => response,
                None => self
                    .transfer
                    .request(&self.url, Some(range))
                    .await
                    .map_err(Failure::Stop)?,
            };
            self.validate_part(&response, range)?;
            let count = self
                .read(response, &mut output[written..], 0)
                .await
                .map_err(Failure::Stop)?;
            written += count;
            if written == output.len() {
                return Ok(());
            }
            tracing::debug!(
                offset,
                written,
                "[app-update] incomplete range, resuming at missing bytes"
            );
        }
        Err(Failure::Sequential)
    }

    async fn full(&self, response: Response, output: &mut [u8]) -> Result<(), String> {
        if response.status() != StatusCode::OK {
            return Err(format!("Update download HTTP {}", response.status()));
        }
        if !matches_body(&response, output.len())
            || response.headers().contains_key(header::CONTENT_RANGE)
        {
            return Err("Update download response does not match the release".into());
        }
        // 分段任务已全部结束，顺序下载覆盖整个文件。只上报超过原进度的新增字节。
        let overlap = self.received.load(Ordering::Relaxed);
        if self.read(response, output, overlap).await? != output.len() {
            return Err("Update download interrupted".into());
        }
        Ok(())
    }

    async fn read(
        &self,
        mut response: Response,
        output: &mut [u8],
        mut overlap: usize,
    ) -> Result<usize, String> {
        let mut written = 0;
        loop {
            let chunk = match response.chunk().await {
                Ok(Some(chunk)) => chunk,
                Ok(None) => return Ok(written),
                Err(_) if written < output.len() => return Ok(written),
                Err(_) => return Err("Update download interrupted".into()),
            };
            if chunk.len() > output.len() - written {
                return Err("Update download exceeds the declared size".into());
            }
            let next = written + chunk.len();
            output[written..next].copy_from_slice(&chunk);
            written = next;
            let fresh = chunk.len().saturating_sub(overlap);
            overlap = overlap.saturating_sub(chunk.len());
            self.received.fetch_add(fresh, Ordering::Relaxed);
            self.transfer.advance(fresh);
        }
    }
}
