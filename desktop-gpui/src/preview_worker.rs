use base64::Engine;
use std::{
    io::{Read, Write},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
const TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) fn run(
    (source, limit): (&str, u64),
    request: &[u8],
    cancel: Arc<AtomicBool>,
) -> Result<(ExitStatus, Vec<u8>), String> {
    let mut child = spawn_worker(source)?;
    if let Err(error) = child
        .stdin
        .take()
        .expect("piped preview input")
        .write_all(request)
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error.to_string());
    }
    collect_worker(child, cancel, limit)
}
fn spawn_worker(source: &str) -> Result<Child, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let script: Vec<u8> = source.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(script);
    let executable = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .ok_or("无法定位 Windows 预览组件")?
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    Command::new(executable)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())
}
fn collect_worker(
    mut child: Child,
    cancel: Arc<AtomicBool>,
    limit: u64,
) -> Result<(ExitStatus, Vec<u8>), String> {
    let output = child.stdout.take().expect("piped PDF output");
    let errors = child.stderr.take().expect("piped PDF errors");
    let stdout = std::thread::spawn(move || read_output(output, limit));
    let stderr = std::thread::spawn(move || read_output(errors, 4096));
    let status = wait(&mut child, &cancel);
    let output = stdout.join().map_err(|_| "预览输出读取失败")?;
    let _ = stderr.join();
    Ok((status?, output?))
}
fn wait(child: &mut Child, cancel: &AtomicBool) -> Result<ExitStatus, String> {
    let started = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) || started.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err("预览已取消或超时，请重试".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.to_string());
            }
        }
    }
}
fn read_output(reader: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("文件超过预览大小限制".into());
    }
    Ok(bytes)
}
