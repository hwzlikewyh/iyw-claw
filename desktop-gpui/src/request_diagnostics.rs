use crate::{request_error::sanitize, workspace::Workspace};
use gpui_kit::*;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const CACHE_DURATION: Duration = Duration::from_secs(60);
const GIB: f64 = 1024. * 1024. * 1024.;

#[derive(Default)]
pub(crate) struct Diagnostics {
    pub loading: bool,
    pub lines: Vec<String>,
    requested: Option<Instant>,
    generation: u64,
}

impl Diagnostics {
    pub(crate) fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.loading = false;
        self.requested = None;
    }
}

impl Workspace {
    pub(crate) fn diagnose_request(&mut self, force: bool, cx: &mut Context<Self>) {
        let state = &mut self.failure.diagnostics;
        if state.loading
            || (!force
                && state
                    .requested
                    .is_some_and(|t| t.elapsed() < CACHE_DURATION))
        {
            return;
        }
        state.loading = true;
        state.requested = Some(Instant::now());
        state.generation = state.generation.wrapping_add(1);
        let generation = state.generation;
        let epoch = self.epoch;
        let connection = self.connection.clone();
        self.run(
            cx,
            |api| api.call::<Value>("inspect_request_host", json!({})),
            move |s, result, _| {
                if s.epoch != epoch
                    || s.connection != connection
                    || s.failure.diagnostics.generation != generation
                {
                    return;
                }
                s.failure.diagnostics.loading = false;
                s.failure.diagnostics.lines = match result {
                    Ok(sample) => describe(&sample),
                    Err(error) => vec![format!("诊断暂不可用：{}", sanitize(&error))],
                };
            },
        );
    }

    pub(crate) fn sync_request_status(&mut self, data: &Value, cx: &mut Context<Self>) {
        self.failure.retry.sync(data);
        self.watch_retry(cx);
        if self.failure.needs_diagnosis || self.failure.retry.diagnose {
            self.diagnose_request(false, cx);
        }
    }
}

fn describe(sample: &Value) -> Vec<String> {
    let time = sample["sampledAt"]
        .as_str()
        .and_then(|s| crate::relative_time::MessageTime::parse(s, true))
        .map(|t| t.local_clock)
        .unwrap_or_else(|| "未记录".into());
    let mut lines = vec![format!("主机诊断采样时间 {time}")];
    lines.push(gateway_line(&sample["gateway"]));
    let resources = &sample["resources"];
    lines.push(match resources["cpuPercent"].as_f64() {
        Some(cpu) => format!(
            "CPU {cpu:.1}% · 采样 {} ms",
            resources["cpuSampleMs"].as_u64().unwrap_or(0)
        ),
        None => "CPU 暂无采样结果".into(),
    });
    lines.push(capacity("可用内存", resources));
    let pressure = match resources["pressure"].as_str() {
        Some("emergency") => "内存紧张",
        Some("shrinking") => "可用内存正在减少",
        Some("comfortable") => "内存充足",
        _ => "内存压力未知",
    };
    lines.push(pressure.into());
    lines.push(capacity("临时存储可用空间", &sample["disk"]));
    lines.push(disk_line(&sample["disk"]));
    lines
}

fn capacity(label: &str, value: &Value) -> String {
    match (
        value["availableBytes"].as_f64(),
        value["totalBytes"].as_f64(),
    ) {
        (Some(available), Some(total)) => {
            format!("{label} {:.2} / {:.2} GiB", available / GIB, total / GIB)
        }
        _ => format!("{label}暂无采样结果"),
    }
}

fn gateway_line(gateway: &Value) -> String {
    if let Some(failure) = gateway["failure"].as_str() {
        let cause = match failure {
            "configuration" => "网关配置不可用",
            "dns" => "地址解析失败",
            "dnsTimeout" => "地址解析超时",
            "tcp" => "连接失败",
            "tcpTimeout" => "连接超时",
            "tls" => "安全连接失败",
            "http" => "HTTP 探测失败",
            "httpTimeout" => "HTTP 探测超时",
            _ => "探测不可用",
        };
        return format!("模型网关 {cause}{}（采样时状态）", os_code(gateway));
    }
    let Some(status) = gateway["httpStatus"].as_u64() else {
        return "模型网关暂无探测结果".into();
    };
    let mut parts = vec![format!("模型网关 HTTP {status}")];
    for (field, label) in [("dnsMs", "DNS"), ("tcpMs", "TCP"), ("httpMs", "HTTP")] {
        if let Some(ms) = gateway[field].as_f64() {
            parts.push(format!("{label} {ms:.0} ms"));
        }
    }
    parts.join(" · ")
}

fn disk_line(disk: &Value) -> String {
    let io = &disk["io"];
    if let Some(failure) = io["failure"].as_str() {
        let cause = match failure {
            "full" => "空间已满",
            "denied" => "没有访问权限",
            "readonly" => "只读",
            "quota" => "配额已用完",
            _ => "读写失败",
        };
        return format!("临时存储{cause}{}", os_code(io));
    }
    match (io["writeMs"].as_f64(), io["readMs"].as_f64()) {
        (Some(write), Some(read)) => {
            format!("临时存储读写探测 写入 {write:.1} ms · 读取 {read:.1} ms")
        }
        _ if disk["failure"] == "timeout" => "临时存储读写探测超时".into(),
        _ if disk["failure"] == "busy" => "临时存储诊断正在忙，请稍后重试".into(),
        _ => "临时存储暂无读写探测结果".into(),
    }
}

fn os_code(value: &Value) -> String {
    value["osCode"]
        .as_i64()
        .map(|code| format!(" · 系统错误码 {code}"))
        .unwrap_or_default()
}
