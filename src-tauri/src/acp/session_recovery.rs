use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sacp::schema::{Error, ErrorCode};

use crate::models::agent::AgentType;

const TOTAL_TIMEOUT: Duration = Duration::from_secs(60);
const RESUME_TIMEOUT: Duration = Duration::from_secs(20);
pub(super) const SESSION_WRITER_BUSY: &str = "session_writer_busy";

#[derive(Debug, Clone, Copy)]
pub enum RecoveryStage {
    Resume,
    Load,
}

#[derive(Debug, Clone, Copy)]
pub struct RecoveryProgressSnapshot {
    pub stage: RecoveryStage,
    pub elapsed_ms: u128,
    pub remaining_ms: u128,
}

#[derive(Debug)]
pub struct RecoveryProgress {
    stage: AtomicU8,
    started_at: Mutex<Option<Instant>>,
}

impl RecoveryProgress {
    pub fn new() -> Self {
        Self {
            stage: AtomicU8::new(0),
            started_at: Mutex::new(None),
        }
    }

    pub fn begin(&self, stage: RecoveryStage) {
        *self.started_at.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        self.set_stage(stage);
    }

    pub fn set_stage(&self, stage: RecoveryStage) {
        let value = match stage {
            RecoveryStage::Resume => 1,
            RecoveryStage::Load => 2,
        };
        self.stage.store(value, Ordering::Release);
    }

    pub fn finish(&self) {
        self.stage.store(0, Ordering::Release);
        *self.started_at.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn take(&self) -> Option<RecoveryProgressSnapshot> {
        let stage = match self.stage.swap(0, Ordering::AcqRel) {
            1 => RecoveryStage::Resume,
            2 => RecoveryStage::Load,
            _ => return None,
        };
        let started_at = self
            .started_at
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()?;
        let elapsed = started_at.elapsed();
        Some(RecoveryProgressSnapshot {
            stage,
            elapsed_ms: elapsed.as_millis(),
            remaining_ms: TOTAL_TIMEOUT.saturating_sub(elapsed).as_millis(),
        })
    }
}

impl RecoveryStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Resume => "resume",
            Self::Load => "load",
        }
    }
}

#[derive(Debug)]
pub enum RecoveryFailure {
    Timeout,
    WriterBusy,
    Transport(String),
    InvalidResponse(String),
    Remote(Error),
    Unavailable(String),
}

impl RecoveryFailure {
    pub fn from_request_error(error: Error, agent: AgentType, session_id: &str) -> Self {
        if agent == AgentType::Codex && writer_is_busy(&error, session_id) {
            Self::WriterBusy
        } else if is_transport_error(&error) {
            Self::Transport(error.to_string())
        } else if is_local_request_error(&error) {
            Self::InvalidResponse(error.to_string())
        } else {
            Self::Remote(error)
        }
    }

    pub fn allows_load_fallback(&self) -> bool {
        matches!(self, Self::Remote(_))
    }

    pub fn category(&self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::WriterBusy => "writer_busy",
            Self::Transport(_) => "transport",
            Self::InvalidResponse(_) => "invalid_response",
            Self::Remote(_) => "remote_rpc",
            Self::Unavailable(_) => "unavailable",
        }
    }

    pub fn stable_code(&self) -> &'static str {
        match self {
            Self::Timeout => "session_recovery_timeout",
            Self::WriterBusy => SESSION_WRITER_BUSY,
            Self::Transport(_) => "session_recovery_transport",
            Self::InvalidResponse(_) => "session_recovery_invalid_response",
            Self::Remote(error) => classify_remote_error(error),
            Self::Unavailable(_) => "session_unavailable",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Timeout => "Session recovery timed out".to_string(),
            Self::WriterBusy => SESSION_WRITER_BUSY.to_string(),
            Self::Transport(message)
            | Self::InvalidResponse(message)
            | Self::Unavailable(message) => message.clone(),
            Self::Remote(error) => error.to_string(),
        }
    }
}

// 进程内桥接把星河的 RPC 错误放进 ACP data。只认正在恢复的线程，其他
// -32600 错误（例如历史不存在）仍按原有的恢复策略处理。
fn writer_is_busy(error: &Error, session_id: &str) -> bool {
    let detail = error
        .data
        .as_ref()
        .and_then(serde_json::Value::as_str)
        .unwrap_or(&error.message);
    let reason = detail
        .strip_prefix("星河 RPC error (-32600): ")
        .unwrap_or(detail);
    matches!(
        reason
            .strip_prefix("thread ")
            .and_then(|s| s.strip_prefix(session_id)),
        Some(" already has an active writer")
            | Some(" already has a live local writer")
            | Some(" is closing; retry thread/resume after the thread is closed")
    )
}

#[derive(Debug)]
pub struct RecoveryBudget {
    started_at: Instant,
}

impl RecoveryBudget {
    pub fn start() -> Self {
        Self {
            started_at: Instant::now(),
        }
    }

    pub fn timeout_for(&self, stage: RecoveryStage) -> Option<Duration> {
        let remaining = TOTAL_TIMEOUT.checked_sub(self.started_at.elapsed())?;
        let timeout = match stage {
            RecoveryStage::Resume => remaining.min(RESUME_TIMEOUT),
            RecoveryStage::Load => remaining,
        };
        (!timeout.is_zero()).then_some(timeout)
    }

    pub fn elapsed_ms(&self) -> u128 {
        self.started_at.elapsed().as_millis()
    }

    pub fn remaining_ms(&self) -> u128 {
        TOTAL_TIMEOUT
            .saturating_sub(self.started_at.elapsed())
            .as_millis()
    }
}

fn classify_remote_error(error: &Error) -> &'static str {
    if matches!(error.code, ErrorCode::ResourceNotFound) {
        "resource_not_found"
    } else {
        "session_unavailable"
    }
}

fn is_transport_error(error: &Error) -> bool {
    if !matches!(error.code, ErrorCode::InternalError) {
        return false;
    }
    error
        .data
        .as_ref()
        .and_then(serde_json::Value::as_str)
        .is_some_and(|data| {
            (data.starts_with("response to `") && data.contains("never received:"))
                || data.starts_with("failed to send outgoing request `")
        })
}

fn is_local_request_error(error: &Error) -> bool {
    matches!(error.code, ErrorCode::InternalError)
        && error
            .data
            .as_ref()
            .and_then(serde_json::Value::as_str)
            .is_some_and(|data| data.starts_with("failed to create untyped request for `"))
}
