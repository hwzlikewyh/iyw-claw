//! 恢复会话时，前一个运行时可能仍在刷写历史。只等待同一线程的写锁。

use std::io;
use std::sync::Arc;
use std::time::Duration;

use codex_protocol::ThreadId;
use tokio::sync::OwnedMutexGuard;
use tokio::time::Instant;
use tracing::info;
use tracing::warn;

use super::super::LocalThreadStore;
use super::super::WriterLockGuard;
use crate::ThreadStoreError;
use crate::ThreadStoreResult;

// 同进程释放立即唤醒。跨进程或短暂的目录协调冲突由定时复查兜底。
const HANDOFF_TIMEOUT: Duration = Duration::from_secs(2);
const RECHECK_INTERVAL: Duration = Duration::from_millis(50);

type ResumeOwnership = (OwnedMutexGuard<u64>, WriterLockGuard);

async fn try_acquire(
    store: &LocalThreadStore,
    thread_id: ThreadId,
) -> ThreadStoreResult<Option<ResumeOwnership>> {
    let cursor = store.live_writer_locks.lock(thread_id).await;
    if store.live_recorders.lock().await.contains_key(&thread_id) {
        return Ok(None);
    }
    match store
        .writer_lock_coordinator
        .try_acquire_for_resume(thread_id)
    {
        Ok(writer) => Ok(Some((cursor, Arc::new(writer)))),
        Err(err) if err.kind() == io::ErrorKind::WouldBlock => Ok(None),
        Err(err) => Err(ThreadStoreError::Internal {
            message: err.to_string(),
        }),
    }
}

pub(super) async fn acquire(
    store: &LocalThreadStore,
    thread_id: ThreadId,
) -> ThreadStoreResult<ResumeOwnership> {
    let started = Instant::now();
    let deadline = started + HANDOFF_TIMEOUT;
    let mut retries = 0;
    while Instant::now() < deadline {
        let released = store.writer_lock_coordinator.writer_released();
        let Ok(result) = tokio::time::timeout_at(deadline, try_acquire(store, thread_id)).await
        else {
            break;
        };
        if let Some(ownership) = result? {
            if retries > 0 {
                info!(%thread_id, retries, elapsed_ms = started.elapsed().as_millis(),
                    "resumed thread after writer handoff");
            }
            return Ok(ownership);
        }
        // try_acquire 已释放本地互斥锁，旧连接可以并行完成收尾。
        let next = (Instant::now() + RECHECK_INTERVAL).min(deadline);
        let _ = tokio::time::timeout_at(next, released).await;
        retries += 1;
    }
    warn!(%thread_id, retries, elapsed_ms = started.elapsed().as_millis(),
        "thread writer still active after handoff timeout");
    Err(ThreadStoreError::Conflict {
        message: format!("thread {thread_id} already has an active writer"),
    })
}
