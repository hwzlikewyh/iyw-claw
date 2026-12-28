use super::data::{Process, Stats};
use std::time::Instant;
use windows_sys::Win32::{
    Foundation::{FILETIME, HANDLE},
    System::Threading::{GetActiveProcessorCount, GetCurrentProcess, GetProcessTimes},
};

// Windows 的 PROCESS_MEMORY_COUNTERS_EX。只读取当前 GPUI 进程，不枚举或打开其他进程。
#[derive(Default)]
#[repr(C)]
struct MemoryCounters {
    cb: u32,
    faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
    private_usage: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn K32GetProcessMemoryInfo(process: HANDLE, counters: *mut MemoryCounters, size: u32) -> i32;
}

pub(super) struct Sample {
    started: Instant,
    ticks: u64,
}

fn cpu_ticks() -> Option<u64> {
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    let ok = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user)
    };
    let ticks = |v: FILETIME| u64::from(v.dwHighDateTime) << 32 | u64::from(v.dwLowDateTime);
    (ok != 0).then(|| ticks(kernel) + ticks(user))
}

impl Sample {
    pub(super) fn start() -> Option<Self> {
        if crate::service::local::current().is_some() {
            return None;
        }
        Some(Self { started: Instant::now(), ticks: cpu_ticks()? })
    }

    fn process(self) -> Option<Process> {
        const TICKS_PER_SEC: f64 = 10_000_000.;
        const ALL_PROCESSOR_GROUPS: u16 = u16::MAX;
        let ticks = cpu_ticks()?.checked_sub(self.ticks)?;
        let wall = self.started.elapsed().as_secs_f64();
        let cores = unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) };
        if cores == 0 || wall == 0. { return None; }
        let size = std::mem::size_of::<MemoryCounters>() as u32;
        let mut counters = MemoryCounters { cb: size, ..Default::default() };
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
        if ok == 0 { return None; }
        Some(Process {
            pid: std::process::id(),
            parent_pid: None,
            display_name: "原助理桌面窗口".into(),
            agent_type: None,
            is_main_process: false,
            cpu_usage: (ticks as f64 * 100. / TICKS_PER_SEC / wall / f64::from(cores)).min(100.),
            memory_bytes: counters.working_set as u64,
            private_memory_bytes: Some(counters.private_usage as u64),
            group_id: Some("desktop".into()),
            group_display_name: Some("桌面窗口".into()),
            process_role: Some("desktop".into()),
        })
    }

    pub(super) fn merge(self, stats: &mut Stats) {
        if stats.processes.iter().any(|p| p.pid == std::process::id()) { return; }
        let Some(process) = self.process() else { return };
        stats.cpu_usage += process.cpu_usage;
        stats.private_memory_used_bytes = stats.private_memory_used_bytes
            .zip(process.private_memory_bytes).map(|(server, desktop)| server + desktop);
        stats.processes.push(process);
    }
}
