use std::io::{self, Read, Seek, Write};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use sysinfo::{Disks, System};
use tokio::sync::{Mutex, Semaphore};

const SAMPLE_TTL: Duration = Duration::from_secs(10);
const BLOCKING_TIMEOUT: Duration = Duration::from_secs(4);
const PROBE_BYTES: usize = 4096;
static SAMPLE: Mutex<Option<(Instant, Value)>> = Mutex::const_new(None);
static DISK_SLOT: Semaphore = Semaphore::const_new(1);

#[cfg_attr(feature = "tauri-runtime", tauri::command)]
pub async fn inspect_request_host() -> Value {
    let mut cache = SAMPLE.lock().await;
    if let Some((sampled, value)) = cache.as_ref() {
        if sampled.elapsed() < SAMPLE_TTL {
            return value.clone();
        }
    }
    let sampled_at = chrono::Utc::now();
    let (resources, disk, gateway) = tokio::join!(
        bounded_sample(sample_resources),
        inspect_disk(),
        super::gateway_probe::inspect(),
    );
    let value = json!({ "sampledAt": sampled_at, "resources": resources,
        "disk": disk, "gateway": gateway });
    *cache = Some((Instant::now(), value.clone()));
    value
}

async fn bounded_sample(work: impl FnOnce() -> Value + Send + 'static) -> Value {
    match tokio::time::timeout(BLOCKING_TIMEOUT, tokio::task::spawn_blocking(work)).await {
        Ok(Ok(sample)) => sample,
        Ok(Err(_)) => json!({ "failure": "unavailable" }),
        Err(_) => json!({ "failure": "timeout" }),
    }
}

fn sample_resources() -> Value {
    let mut system = System::new();
    system.refresh_cpu_usage();
    let started = Instant::now();
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    system.refresh_cpu_usage();
    let sample_ms = started.elapsed().as_millis() as u64;
    system.refresh_memory();
    let memory = crate::acp::resource_governor::system_memory_snapshot(
        system.total_memory(),
        system.available_memory(),
    );
    json!({ "cpuPercent": (!system.cpus().is_empty()).then(|| system.global_cpu_info().cpu_usage()),
        "cpuSampleMs": sample_ms, "totalBytes": memory.total_bytes,
        "availableBytes": memory.available_bytes, "pressure": memory.pressure.as_str() })
}

async fn inspect_disk() -> Value {
    let Ok(permit) = DISK_SLOT.try_acquire() else {
        return json!({ "failure": "busy" });
    };
    bounded_sample(move || {
        // 阻塞的文件系统调用可能比界面等待得更久，同时最多保留一个探针。
        let _permit = permit;
        let temp = std::env::temp_dir();
        let io = sample_file();
        let volume = temp.canonicalize().ok().and_then(|path| {
            let disks = Disks::new_with_refreshed_list();
            disks
                .iter()
                .filter_map(|disk| {
                    let mount = disk.mount_point().canonicalize().ok()?;
                    path.starts_with(&mount).then(|| {
                        (
                            mount.components().count(),
                            disk.available_space(),
                            disk.total_space(),
                        )
                    })
                })
                .max_by_key(|(depth, _, _)| *depth)
        });
        json!({ "availableBytes": volume.map(|v| v.1), "totalBytes": volume.map(|v| v.2),
            "probeBytes": PROBE_BYTES, "io": io })
    })
    .await
}

fn sample_file() -> Value {
    let mut stage = "create";
    let mut write_ms = None;
    let mut read_ms = None;
    let result = (|| -> io::Result<()> {
        let mut file = tempfile::tempfile()?;
        let bytes = [0xa5; PROBE_BYTES];
        let start = Instant::now();
        stage = "write";
        file.write_all(&bytes)?;
        stage = "sync";
        file.sync_data()?;
        write_ms = Some(start.elapsed().as_secs_f64() * 1000.0);
        stage = "read";
        let start = Instant::now();
        file.rewind()?;
        let mut read = [0; PROBE_BYTES];
        file.read_exact(&mut read)?;
        read_ms = Some(start.elapsed().as_secs_f64() * 1000.0);
        if read != bytes {
            stage = "verify";
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    })();
    let error = result.err();
    json!({ "writeMs": write_ms, "readMs": read_ms, "stage": error.as_ref().map(|_| stage),
        "failure": error.as_ref().map(|e| match e.kind() {
            io::ErrorKind::StorageFull => "full", io::ErrorKind::PermissionDenied => "denied",
            io::ErrorKind::ReadOnlyFilesystem => "readonly", io::ErrorKind::QuotaExceeded => "quota",
            _ => "io" }), "osCode": error.and_then(|e| e.raw_os_error()) })
}
