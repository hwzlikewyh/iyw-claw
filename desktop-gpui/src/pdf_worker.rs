use base64::Engine;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(20);
const MAX_OUTPUT: u64 = 24 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Renderer {
    worker: Mutex<Option<Worker>>,
    stopped: AtomicBool,
}

impl Renderer {
    pub(super) fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub(super) fn request(
        &self,
        bytes: &[u8],
        cancelled: Arc<AtomicBool>,
        identity: Option<&super::super::cache::Identity>,
    ) -> Result<Vec<u8>, String> {
        let mut slot = self.worker.lock().map_err(|_| "PDF 渲染线程不可用")?;
        if self.stopped.load(Ordering::Relaxed) || cancelled.load(Ordering::Relaxed) {
            return Err("PDF 预览已取消".into());
        }
        if slot.is_none() {
            if identity.is_some_and(|file| !file.unchanged()) {
                return Err("PDF 源文件已更改或移除，请重新打开预览".into());
            }
            *slot = Some(Worker::open()?);
        }
        let result = slot
            .as_mut()
            .expect("PDF worker initialized")
            .request(bytes, &self.stopped);
        if result.is_err() {
            slot.take();
        }
        result
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.stop();
        let slot = self
            .worker
            .get_mut()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(worker) = slot.take() {
            // 关闭时在后台回收空闲进程，避免阻塞原生窗口的退出动画。
            std::thread::spawn(move || drop(worker));
        }
    }
}

struct Worker {
    child: Child,
    replies: mpsc::Receiver<Result<Vec<u8>, String>>,
    stdout: Option<JoinHandle<()>>,
    stderr: Option<JoinHandle<()>>,
}

impl Worker {
    fn open() -> Result<Self, String> {
        let mut child = spawn()?;
        let output = child.stdout.take().expect("piped PDF output");
        let errors = child.stderr.take().expect("piped PDF errors");
        let (send, replies) = mpsc::channel();
        let stdout = std::thread::spawn(move || read_replies(output, send));
        let stderr = std::thread::spawn(move || {
            let _ = std::io::copy(&mut errors.take(4096), &mut std::io::sink());
        });
        Ok(Self {
            child,
            replies,
            stdout: Some(stdout),
            stderr: Some(stderr),
        })
    }

    fn request(&mut self, request: &[u8], stopped: &AtomicBool) -> Result<Vec<u8>, String> {
        let input = self.child.stdin.as_mut().ok_or("PDF 渲染输入已关闭")?;
        input
            .write_all(request)
            .and_then(|_| input.write_all(b"\n"))
            .and_then(|_| input.flush())
            .map_err(|_| "PDF 渲染进程已退出，请重试")?;
        let start = Instant::now();
        loop {
            if stopped.load(Ordering::Relaxed) {
                return Err("PDF 预览已关闭".into());
            }
            if start.elapsed() > TIMEOUT {
                return Err("PDF 页面渲染超时，请重试".into());
            }
            match self.replies.recv_timeout(POLL) {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("PDF 渲染进程已退出，请重试".into())
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.stdout.take() {
            let _ = reader.join();
        }
        if let Some(reader) = self.stderr.take() {
            let _ = reader.join();
        }
    }
}

fn spawn() -> Result<Child, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let script: Vec<_> = include_str!("pdf_render.ps1")
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(script);
    let executable = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .ok_or("无法定位 Windows PDF 组件")?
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

fn read_replies(output: impl Read, send: mpsc::Sender<Result<Vec<u8>, String>>) {
    let mut reader = BufReader::new(output);
    loop {
        let mut bytes = Vec::new();
        let result = Read::by_ref(&mut reader)
            .take(MAX_OUTPUT + 1)
            .read_until(b'\n', &mut bytes);
        let message = match result {
            Ok(0) => Err("PDF 渲染进程已退出".into()),
            Ok(_) if bytes.len() as u64 > MAX_OUTPUT => Err("PDF 页面超过预览大小限制".into()),
            Ok(_) => Ok(bytes),
            Err(_) => Err("PDF 页面读取失败".into()),
        };
        let failed = message.is_err();
        if send.send(message).is_err() || failed {
            break;
        }
    }
}
