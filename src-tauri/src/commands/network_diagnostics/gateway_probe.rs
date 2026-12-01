use std::time::{Duration, Instant};

use reqwest::{Client, Url};
use serde_json::{json, Value};
use tokio::net::{lookup_host, TcpStream};
use tokio::time::timeout;

const DNS_TIMEOUT: Duration = Duration::from_secs(2);
const TCP_TIMEOUT: Duration = Duration::from_secs(2);
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);

pub(super) async fn inspect() -> Value {
    let configured = crate::acp::provider_overlay::cloud_model_gateway_base_url();
    let Some((url, host, port)) = probe_target(&configured) else {
        return json!({ "failure": "configuration" });
    };
    let mut sample = json!({ "origin": url.origin().ascii_serialization() });
    let start = Instant::now();
    let resolved = timeout(DNS_TIMEOUT, lookup_host((host.as_str(), port))).await;
    let addresses: Vec<_> = match resolved {
        Ok(Ok(addrs)) => addrs.collect(),
        Ok(Err(_)) => return failed(sample, "dns"),
        Err(_) => return failed(sample, "dnsTimeout"),
    };
    if addresses.is_empty() {
        return failed(sample, "dns");
    }
    sample["dnsMs"] = json!(start.elapsed().as_millis() as u64);
    let start = Instant::now();
    match timeout(TCP_TIMEOUT, TcpStream::connect(addresses.as_slice())).await {
        Ok(Ok(_)) => sample["tcpMs"] = json!(start.elapsed().as_millis() as u64),
        Ok(Err(e)) => {
            sample["osCode"] = json!(e.raw_os_error());
            return failed(sample, "tcp");
        }
        Err(_) => return failed(sample, "tcpTimeout"),
    }
    check_http(url, sample).await
}

fn probe_target(configured: &str) -> Option<(Url, String, u16)> {
    // 仅探测已配置网关的 origin，去掉认证信息、模型路径、查询参数。
    let base = Url::parse(configured).ok()?;
    if !matches!(base.scheme(), "http" | "https") {
        return None;
    }
    let url = Url::parse(&base.origin().ascii_serialization()).ok()?;
    let host = url
        .host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let port = url.port_or_known_default()?;
    Some((url, host, port))
}

async fn check_http(url: Url, mut sample: Value) -> Value {
    let Ok(client) = Client::builder()
        .no_proxy()
        .timeout(HTTP_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return failed(sample, "configuration");
    };
    let started = Instant::now();
    match client.head(url).send().await {
        Ok(response) => {
            sample["httpStatus"] = json!(response.status().as_u16());
            sample["httpMs"] = json!(started.elapsed().as_millis() as u64);
            sample
        }
        Err(error) => {
            use std::error::Error;
            let mut cause = error.source();
            while let Some(source) = cause {
                let detail = source.to_string().to_ascii_lowercase();
                if ["certificate", "tls", "ssl", "cert_e_", "sec_e_"]
                    .iter()
                    .any(|s| detail.contains(s))
                {
                    return failed(sample, "tls");
                }
                cause = source.source();
            }
            failed(
                sample,
                if error.is_timeout() {
                    "httpTimeout"
                } else {
                    "http"
                },
            )
        }
    }
}

fn failed(mut sample: Value, reason: &str) -> Value {
    sample["failure"] = json!(reason);
    sample
}
