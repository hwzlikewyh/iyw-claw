//! 受管会话的提前压缩建议。只保存耗时与用量，原生窗口仍负责硬限额。

use crate::client_common::ResponseEvent;
use crate::client_common::SamplingOutput;
use crate::client_common::sampling_output;
use codex_protocol::ThreadId;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::Weak;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::time::Instant;

const SAMPLE_COUNT: usize = 5;
const MAX_OBSERVATIONS: usize = 256;
const MAX_AGE: Duration = Duration::from_secs(2 * 60 * 60);
const MIN_LIMIT: u64 = 120_000;
const LONG_INPUT_DIVISOR: u64 = 3;
const RESUME_DIVISOR: u64 = 2;
const SLOW: Duration = Duration::from_secs(30);
const VERY_SLOW: Duration = Duration::from_secs(60);
const SLOW_PERCENT: u64 = 75;
const VERY_SLOW_PERCENT: u64 = 60;
const FULL_PERCENT: u64 = 100;

#[derive(Debug, PartialEq, Eq)]
struct Route {
    model: String,
    channel: Option<String>,
}

struct Observation {
    route: Arc<Route>,
    at: Instant,
    input: u64,
    latency: Duration,
}

#[derive(Default)]
struct Registry {
    active: HashMap<ThreadId, Weak<AdaptiveCompaction>>,
    recent: VecDeque<Observation>,
}

static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(Default::default);

/// 宿主在接收回合时绑定网关选择。SDK 的默认模型名可能由多个真实模型共用。
#[derive(Debug)]
pub struct AdaptiveCompaction {
    route: Arc<Route>,
    base: u64,
    limit: AtomicU64,
    paused: AtomicBool,
}

impl AdaptiveCompaction {
    pub fn bind(
        thread: &str,
        (model, channel): (&str, Option<&str>),
        base: u64,
    ) -> Option<Arc<Self>> {
        if base <= MIN_LIMIT {
            return None;
        }
        let thread = ThreadId::from_string(thread).ok()?;
        let route = Arc::new(Route {
            model: model.to_owned(),
            channel: channel.map(str::to_owned),
        });
        let mut registry = REGISTRY.lock().ok()?;
        registry
            .active
            .retain(|_, binding| binding.strong_count() > 0);
        let previous = registry
            .active
            .get(&thread)
            .and_then(Weak::upgrade)
            .filter(|previous| previous.route == route && previous.base == base);
        let paused = previous
            .as_ref()
            .is_some_and(|old| old.paused.load(Ordering::Relaxed));
        let limit = previous.map_or(base, |old| old.limit.load(Ordering::Relaxed));
        let policy = Arc::new(Self {
            route,
            base,
            limit: AtomicU64::new(limit),
            paused: AtomicBool::new(paused),
        });
        policy.refresh(&registry.recent);
        registry.active.insert(thread, Arc::downgrade(&policy));
        Some(policy)
    }

    pub fn threshold(&self) -> u64 {
        if self.paused.load(Ordering::Relaxed) {
            self.base
        } else {
            self.limit.load(Ordering::Relaxed)
        }
    }

    fn refresh(&self, recent: &VecDeque<Observation>) {
        // 只比较已占用至少三分之一原预算的请求，短问答不决定长历史阈值。
        let mut latencies = recent
            .iter()
            .rev()
            .take_while(|sample| sample.at.elapsed() < MAX_AGE)
            .filter(|sample| {
                sample.route == self.route && sample.input >= self.base.div_ceil(LONG_INPUT_DIVISOR)
            })
            .take(SAMPLE_COUNT)
            .map(|sample| sample.latency)
            .collect::<Vec<_>>();
        if latencies.len() < SAMPLE_COUNT {
            self.limit.store(self.base, Ordering::Relaxed);
            return;
        }
        latencies.sort_unstable();
        let median = latencies[SAMPLE_COUNT / 2];
        let percent = if median >= VERY_SLOW {
            VERY_SLOW_PERCENT
        } else if median >= SLOW {
            SLOW_PERCENT
        } else {
            FULL_PERCENT
        };
        let limit = (self.base.saturating_mul(percent) / FULL_PERCENT).max(MIN_LIMIT);
        if self.limit.swap(limit, Ordering::Relaxed) != limit {
            tracing::info!(model = %self.route.model, samples = SAMPLE_COUNT,
                median_ms = median.as_millis(), base = self.base, limit,
                "updated long-context auto-compaction threshold");
        }
    }

    pub(crate) fn due(thread: ThreadId, base: i64, used: i64) -> bool {
        let Some(policy) = active(thread) else {
            return false;
        };
        let limit = policy.threshold();
        u64::try_from(base) == Ok(policy.base)
            && limit < policy.base
            && u64::try_from(used).is_ok_and(|tokens| tokens >= limit)
    }

    pub(crate) fn pause(thread: ThreadId, early: bool) {
        if let Some(policy) = active(thread) {
            if early {
                tracing::info!(thread_id = %thread, base = policy.base, limit = policy.threshold(),
                    "starting early auto-compaction for long context");
            }
            policy.paused.store(true, Ordering::Relaxed);
        }
    }
}

fn active(thread: ThreadId) -> Option<Arc<AdaptiveCompaction>> {
    REGISTRY.lock().ok()?.active.get(&thread)?.upgrade()
}

pub(crate) struct SamplingLatency {
    policy: Weak<AdaptiveCompaction>,
    started: Instant,
    first: Option<Duration>,
}

impl SamplingLatency {
    pub(crate) fn start(thread: ThreadId, started: Instant) -> Option<Self> {
        Some(Self {
            policy: Arc::downgrade(&active(thread)?),
            started,
            first: None,
        })
    }

    pub(crate) fn observe(&mut self, event: &ResponseEvent) {
        if self.first.is_some() {
            return;
        }
        let content = match event {
            ResponseEvent::Completed { .. } => false,
            ResponseEvent::OutputItemDone(item) => {
                crate::turn_timing::response_item_records_turn_ttft(item)
            }
            _ => matches!(sampling_output(event), SamplingOutput::Accepted),
        };
        if content {
            self.first = Some(self.started.elapsed());
        }
    }

    pub(crate) fn complete(self, input_tokens: i64) {
        let (Some(policy), Some(latency), Ok(input)) = (
            self.policy.upgrade(),
            self.first,
            u64::try_from(input_tokens),
        ) else {
            return;
        };
        if input == 0 {
            return;
        }
        // 即使摘要很长或压缩失败，也要等实际输入降到原预算一半后才允许再次提前压缩。
        if input <= policy.base / RESUME_DIVISOR {
            policy.paused.store(false, Ordering::Relaxed);
        }
        if input < policy.base.div_ceil(LONG_INPUT_DIVISOR) {
            return;
        }
        let Ok(mut registry) = REGISTRY.lock() else {
            return;
        };
        if registry.recent.len() == MAX_OBSERVATIONS {
            registry.recent.pop_front();
        }
        registry.recent.push_back(Observation {
            route: Arc::clone(&policy.route),
            at: Instant::now(),
            input,
            latency,
        });
        policy.refresh(&registry.recent);
    }
}
