use crate::{service::Service, workspace::Workspace};
use gpui_kit::*;
use serde::Deserialize;
use serde_json::json;
use std::time::Duration;
#[path = "network_panel_view.rs"]
mod view;

const TRAFFIC_INTERVAL: Duration = Duration::from_secs(2);
const LATENCY_INTERVAL: Duration = Duration::from_secs(60);
const MAX_SAMPLE_GAP_MS: u64 = 15_000;
const KINDS: [(&str, &str); 3] = [
    ("latency", "请求延迟"),
    ("download", "下载速率"),
    ("upload", "上传速率"),
];

#[derive(Deserialize)]
struct Snapshot {
    sampled_at_ms: u64,
    interfaces: Vec<Interface>,
}
#[derive(Deserialize)]
struct Interface {
    name: String,
    received_bytes: u64,
    transmitted_bytes: u64,
}
struct Rates {
    name: String,
    down: f64,
    up: f64,
}
#[derive(Deserialize)]
struct Probe {
    kind: String,
    elapsed_ms: f64,
    mbps: Option<f64>,
}
#[derive(Default)]
pub(crate) struct Network {
    pub(crate) latency: Option<Result<u64, String>>,
    automatic: bool,
    stage: Option<usize>,
    speeds: [Option<Result<f64, String>>; 2],
    traffic: Option<Result<Rates, String>>,
    sampling: Option<Task<()>>,
}
impl Network {
    pub(crate) fn stop_sampling(&mut self) {
        self.sampling = None;
        self.traffic = None;
    }
    fn busy(&self) -> bool {
        self.automatic || self.stage.is_some()
    }
}
fn probe(api: &Service, index: usize) -> Result<f64, String> {
    let kind = KINDS[index].0;
    let value: Probe = api.call("measure_network_speed", json!({"kind":kind}))?;
    let measured = if index == 0 {
        Some(value.elapsed_ms)
    } else {
        value.mbps
    };
    measured
        .filter(|n| value.kind == kind && n.is_finite() && *n >= 0.)
        .ok_or_else(|| "测速回执缺少有效数值".into())
}
fn rates(previous: &Snapshot, current: &Snapshot, preferred: &str) -> Option<Rates> {
    let ms = current.sampled_at_ms.checked_sub(previous.sampled_at_ms)?;
    if ms == 0 || ms > MAX_SAMPLE_GAP_MS {
        return None;
    }
    let factor = 8.0 / (1000.0 * ms as f64);
    current
        .interfaces
        .iter()
        .filter_map(|row| {
            let old = previous
                .interfaces
                .iter()
                .find(|old| old.name == row.name)?;
            Some(Rates {
                name: row.name.clone(),
                down: row.received_bytes.checked_sub(old.received_bytes)? as f64 * factor,
                up: row.transmitted_bytes.checked_sub(old.transmitted_bytes)? as f64 * factor,
            })
        })
        .max_by(|a, b| {
            (a.up + a.down)
                .total_cmp(&(b.up + b.down))
                .then_with(|| (a.name == preferred).cmp(&(b.name == preferred)))
        })
}
impl Workspace {
    pub(crate) fn sample_traffic(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.network.sampling = Some(cx.spawn(async move |owner, cx| {
            let mut previous: Option<Snapshot> = None;
            let mut preferred = String::new();
            loop {
                let client = api.clone();
                let sample = cx
                    .background_executor()
                    .spawn(async move { client.call::<Snapshot>("get_network_traffic", json!({})) })
                    .await;
                let reading = match sample {
                    Ok(snapshot) => {
                        let next = previous
                            .as_ref()
                            .and_then(|old| rates(old, &snapshot, &preferred));
                        let empty = snapshot.interfaces.is_empty();
                        previous = Some(snapshot);
                        if let Some(v) = &next {
                            preferred.clone_from(&v.name);
                        }
                        if empty {
                            Some(Err("未找到可采样的网卡接口".into()))
                        } else {
                            next.map(Ok)
                        }
                    }
                    Err(e) => {
                        previous = None;
                        Some(Err(crate::request_error::sanitize(&e)))
                    }
                };
                if owner
                    .update(cx, |s, cx| {
                        s.network.traffic = reading;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(TRAFFIC_INTERVAL).await;
            }
        }));
    }
    pub(crate) fn watch_latency(&self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |owner, cx| loop {
            let run = owner.update(cx, |s, _| {
                let run = s.visible && !s.network.busy();
                if run {
                    s.network.automatic = true;
                }
                run
            });
            match run {
                Err(_) => break,
                Ok(false) => {}
                Ok(true) => {
                    let client = api.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move { probe(&client, 0) })
                        .await;
                    if owner
                        .update(cx, |s, cx| {
                            s.network.automatic = false;
                            s.network.latency = Some(result.map(|n| n.round() as u64));
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }
            cx.background_executor().timer(LATENCY_INTERVAL).await;
        })
        .detach();
    }
    fn measure_network(&mut self, cx: &mut Context<Self>) {
        if self.network.busy() {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.network.stage = Some(0);
        self.network.speeds = Default::default();
        cx.notify();
        cx.spawn(async move |owner, cx| {
            for index in 0..KINDS.len() {
                let client = api.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { probe(&client, index) })
                    .await;
                if owner
                    .update(cx, |s, cx| {
                        if index == 0 {
                            s.network.latency = Some(result.map(|n| n.round() as u64));
                        } else {
                            s.network.speeds[index - 1] = Some(result);
                        }
                        s.network.stage = (index + 1 < KINDS.len()).then_some(index + 1);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
}
