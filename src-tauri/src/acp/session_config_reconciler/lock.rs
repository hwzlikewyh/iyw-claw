//! 每个 Agent 配置目录共用一把系统文件锁，进程异常退出时由系统释放。
//! 固定的锁文件不能删除，否则不同进程可能锁住不同文件。旧版只认临时标记。

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::acp::connection_tasks::ensure_not_quitting;
use crate::models::agent::AgentType;

use super::ReconcileError;

const LOCK_FILE_NAME: &str = ".iyw-claw.session-config.lock";
const WRITER_FILE_NAME: &str = ".iyw-claw.session-config.writer";
const WRITER_MARKER: &[u8] = b"iyw-claw:session-config:writer-v1\n";
const LOCK_ATTEMPT_COUNT: u32 = 50;
#[cfg(not(test))]
const LOCK_RETRY_DELAY_MS: u64 = 200;

/// 测试模式下缩短重试等待，避免互斥用例在 CI 上拖 10 秒。
fn retry_delay() -> Duration {
    #[cfg(test)]
    {
        Duration::from_millis(5)
    }
    #[cfg(not(test))]
    {
        Duration::from_millis(LOCK_RETRY_DELAY_MS)
    }
}

/// 先移除兼容标记，再由 File 的析构释放写锁。
#[derive(Debug)]
pub struct SessionLockGuard {
    path: PathBuf,
    _writer: fs::File,
}

impl Drop for SessionLockGuard {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.path) {
            tracing::warn!(%error, "[ACP] failed to release session config marker");
        }
    }
}

// Windows 上 PID 可能已被复用。用同一进程句柄比对 FILETIME，权限不足时不接管。
#[cfg(windows)]
fn legacy_owner_exited(pid: u32, metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_INVALID_PARAMETER, FILETIME, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    // SAFETY: 只申请查询权限。成功打开的句柄在查询后关闭一次。
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return io::Error::last_os_error().raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32);
    }
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    let mut status = 0;
    // SAFETY: 句柄在整个查询期间有效，各输出参数指向独立的可写变量。
    let (stopped, timed) = unsafe {
        let stopped = GetExitCodeProcess(handle, &mut status) != 0 && status != STILL_ACTIVE as u32;
        let timed = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) != 0;
        CloseHandle(handle);
        (stopped, timed)
    };
    let started =
        (u64::from(created.dwHighDateTime) << u32::BITS) | u64::from(created.dwLowDateTime);
    let written = metadata.last_write_time();
    stopped || (timed && written != 0 && started > written)
}

#[cfg(unix)]
fn legacy_owner_exited(pid: u32, metadata: &fs::Metadata) -> bool {
    use crate::acp::delegation::parent_watcher::parent_alive;
    use std::time::UNIX_EPOCH;
    use sysinfo::{Pid, ProcessRefreshKind, System};

    let owner = Pid::from_u32(pid);
    let current = Pid::from_u32(std::process::id());
    let mut system = System::new();
    system.refresh_pids_specifics(&[owner, current], ProcessRefreshKind::new());
    match system.process(owner) {
        Some(process) => metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .is_some_and(|written| process.start_time() > written.as_secs()),
        None => system.process(current).is_some() && !parent_alive(pid),
    }
}

fn can_adopt_marker(path: &Path) -> io::Result<bool> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Ok(false);
    }
    // 通过同一文件句柄读取时间和 PID，防止两次查询间旧版替换了文件。
    let file = fs::File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > WRITER_MARKER.len() as u64 {
        return Ok(false);
    }
    let mut marker = Vec::new();
    let limit = WRITER_MARKER.len() as u64 + 1;
    file.take(limit).read_to_end(&mut marker)?;
    // 已经独占 writer，只有上次异常退出才会留下新版标记。
    if marker == WRITER_MARKER {
        return Ok(true);
    }
    let Some(pid) = std::str::from_utf8(&marker)
        .ok()
        .and_then(|text| text.strip_suffix('\n'))
        .and_then(|text| text.parse::<u32>().ok())
        .filter(|pid| *pid > 0 && *pid <= i32::MAX as u32)
    else {
        return Ok(false);
    };
    // 旧版仍可并行退出、重新创建标记。核对后直接接管，避免先删再抢的空隙。
    if !legacy_owner_exited(pid, &metadata) {
        return Ok(false);
    }
    let mut current = Vec::new();
    fs::File::open(path)?
        .take(limit)
        .read_to_end(&mut current)?;
    Ok(current == marker)
}

fn claim_marker(agent: AgentType, root: &Path, path: &Path) -> io::Result<bool> {
    match can_adopt_marker(path) {
        Ok(true) => {
            tracing::info!(%agent, "[ACP] reclaimed abandoned session config marker");
            return Ok(true);
        }
        Ok(false) => return Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    // 原子发布完整标记，避免在创建和写入之间退出留下空文件。
    let mut marker = tempfile::NamedTempFile::new_in(root)?;
    marker.write_all(WRITER_MARKER)?;
    match marker.persist_noclobber(path) {
        Ok(_) => Ok(true),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error.error),
    }
}

fn try_acquire(agent: AgentType, root: &Path) -> io::Result<Option<SessionLockGuard>> {
    let writer = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(WRITER_FILE_NAME))?;
    match writer.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Ok(None),
        Err(fs::TryLockError::Error(error)) => return Err(error),
    }
    let path = root.join(LOCK_FILE_NAME);
    if !claim_marker(agent, root, &path)? {
        return Ok(None);
    }
    Ok(Some(SessionLockGuard {
        path,
        _writer: writer,
    }))
}

pub fn acquire_session_lock(
    agent: AgentType,
    profile_root: &Path,
) -> Result<SessionLockGuard, ReconcileError> {
    fs::create_dir_all(profile_root)
        .map_err(|error| ReconcileError::Failed(format!("create profile dir: {error}")))?;
    let deadline = Instant::now() + retry_delay() * LOCK_ATTEMPT_COUNT;
    loop {
        ensure_not_quitting().map_err(|error| ReconcileError::Failed(error.to_string()))?;
        if let Some(guard) = try_acquire(agent, profile_root).map_err(|error| {
            ReconcileError::Failed(format!("acquire {agent} session config lock: {error}"))
        })? {
            ensure_not_quitting().map_err(|error| ReconcileError::Failed(error.to_string()))?;
            return Ok(guard);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            tracing::warn!(%agent, "[ACP] session config lock timeout");
            return Err(ReconcileError::LockTimeout(format!(
                "agent {agent} config lock held at {}",
                profile_root.join(LOCK_FILE_NAME).display()
            )));
        }
        std::thread::sleep(retry_delay().min(remaining));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_acquire_blocks_while_lock_held() {
        let dir = tempfile::tempdir().expect("tempdir");
        let agent = AgentType::Codex;
        let first = acquire_session_lock(agent, dir.path()).expect("first lock");
        let error = acquire_session_lock(agent, dir.path()).expect_err("second lock must fail");
        assert_eq!(error.code(), "session_config_lock_timeout");
        drop(first);
        // 释放后可再次获取。
        let retry = acquire_session_lock(agent, dir.path()).expect("lock after release");
        drop(retry);
    }

    #[test]
    fn drop_releases_lock_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let agent = AgentType::ClaudeCode;
        let guard = acquire_session_lock(agent, dir.path()).expect("lock");
        let path = guard.path.clone();
        assert!(path.exists());
        drop(guard);
        assert!(!path.exists());
    }
}
