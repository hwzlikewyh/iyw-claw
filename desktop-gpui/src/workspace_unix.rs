use gpui_kit::{App, Global, Window};
use iyw_claw_lib::server_runtime;
use std::{
    env,
    fs::{self, File, OpenOptions, TryLockError},
    io,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt},
        net::UnixDatagram,
    },
    path::{Path, PathBuf},
    process::ExitCode,
};

pub(super) struct WorkspaceInstance {
    _lock: File,
    socket: PathBuf,
    activations: async_channel::Receiver<()>,
}

impl Global for WorkspaceInstance {}

impl Drop for WorkspaceInstance {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}

pub(super) fn launch(initial: Option<PathBuf>, replay: bool) -> ExitCode {
    if initial.as_deref() == Some(Path::new("--backend-only")) {
        return server_runtime::run();
    }
    if server_runtime::dispatch_early() {
        return ExitCode::SUCCESS;
    }
    let workspace = initial.as_deref() == Some(Path::new("--workspace"));
    let external = env::var_os("IYW_GPUI_SERVICE_PORT").is_some() && !workspace;
    if replay || external || (initial.is_some() && !workspace) {
        crate::run_ui(initial, replay, None);
        return ExitCode::SUCCESS;
    }
    match prepare() {
        Ok(Some((instance, socket, send))) => server_runtime::run_desktop(Box::new(move |host| {
            let reader = host.runtime.spawn(forward_activation(socket, send));
            crate::service::local::open(host, || crate::run_ui(None, false, Some(instance)));
            reader.abort();
        })),
        Ok(None) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("原生工作台启动失败：{error}");
            ExitCode::FAILURE
        }
    }
}

type Startup = (WorkspaceInstance, UnixDatagram, async_channel::Sender<()>);

fn prepare() -> io::Result<Option<Startup>> {
    iyw_claw_lib::brand::initialize().map_err(io::Error::other)?;
    let root = crate::preferences_root().ok_or_else(|| io::Error::other("无法定位用户数据目录"))?;
    let data = configured_path("IYW_CLAW_DATA_DIR").unwrap_or_else(|| root.join("data"));
    fs::create_dir_all(&data)?;
    let data = data.canonicalize()?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(data.join("workspace.lock"))?;
    let marker = socket_path(&data, &lock)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            activate(&marker)?;
            return Ok(None);
        }
        Err(TryLockError::Error(error)) => return Err(error),
    }
    let web = static_dir()?;
    if fs::symlink_metadata(&marker).is_ok_and(|meta| meta.file_type().is_socket()) {
        fs::remove_file(&marker)?;
    }
    let socket = UnixDatagram::bind(&marker)?;
    socket.set_nonblocking(true)?;
    let (send, activations) = async_channel::bounded(1);
    let instance = WorkspaceInstance {
        _lock: lock,
        socket: marker,
        activations,
    };
    configure(&data, &web);
    Ok(Some((instance, socket, send)))
}

// macOS 的 sun_path 仅有 104 字节。长路径使用锁文件的设备号和 inode 定位同一实例。
fn socket_path(data: &Path, lock: &File) -> io::Result<PathBuf> {
    const MAX_SOCKET_PATH: usize = 103;
    let path = data.join("workspace.sock");
    if path.as_os_str().len() <= MAX_SOCKET_PATH {
        return Ok(path);
    }
    let identity = lock.metadata()?;
    let dir = Path::new("/tmp").join(format!("iyw-gpui-{}", identity.uid()));
    match fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.is_dir() || meta.uid() != identity.uid() || meta.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "工作台通信目录不安全",
        ));
    }
    Ok(dir.join(format!("{:x}-{:x}.sock", identity.dev(), identity.ino())))
}

fn activate(path: &Path) -> io::Result<()> {
    // 同时启动时，首个进程可能刚拿到锁，还没完成绑定。
    const WAIT: std::time::Duration = std::time::Duration::from_millis(50);
    const ATTEMPTS: usize = 20;
    let client = UnixDatagram::unbound()?;
    client.set_write_timeout(Some(WAIT))?;
    for _ in 0..ATTEMPTS {
        match client.send_to(&[1], path) {
            Ok(_) => return Ok(()),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                ) =>
            {
                std::thread::sleep(WAIT);
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "现有工作台未响应唤起请求",
    ))
}

fn configured_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn static_dir() -> io::Result<PathBuf> {
    let executable = env::current_exe()?;
    let base = executable
        .parent()
        .ok_or_else(|| io::Error::other("无法定位主程序目录"))?;
    let path = configured_path("IYW_CLAW_STATIC_DIR")
        .or_else(|| {
            [base.join("out"), base.join("../Resources/out")]
                .into_iter()
                .find(|dir| dir.join("index.html").is_file())
        })
        .unwrap_or_else(|| iyw_claw_lib::web::find_static_dir_standalone(None));
    for file in [
        "index.html",
        "workspace.html",
        "workspace/panel.html",
        "native-market.html",
    ] {
        if !path.join(file).is_file() {
            return Err(io::Error::other(format!("缺少工作台资源 {file}")));
        }
    }
    path.canonicalize()
}

fn configure(data: &Path, web: &Path) {
    env::set_var("IYW_CLAW_DATA_DIR", data);
    env::set_var("IYW_CLAW_STATIC_DIR", web);
    env::set_var("IYW_CLAW_HOST", "127.0.0.1");
    env::set_var("IYW_CLAW_PORT", "0");
    env::set_var("IYW_GPUI_BROWSER_HOST", "1");
    for (name, path) in [
        ("IYW_CLAW_HOME", data.to_owned()),
        ("IYW_CLAW_AGENT_STORAGE_DIR", data.join("agents")),
        ("IYW_CLAW_LOG_DIR", data.join("logs")),
        (
            "IYW_GPUI_BROWSER_PROFILE",
            data.join("browser/profiles/webview"),
        ),
    ] {
        if configured_path(name).is_none() {
            env::set_var(name, path);
        }
    }
}

// 只传递“显示主窗口”通知，不从其他进程接收命令或文件。
async fn forward_activation(socket: UnixDatagram, send: async_channel::Sender<()>) {
    let Ok(socket) = tokio::net::UnixDatagram::from_std(socket) else {
        return;
    };
    let mut buf = [0; 1];
    while let Ok(size) = socket.recv(&mut buf).await {
        if size == 1 && buf[0] == 1 {
            let _ = send.try_send(());
        }
    }
}

impl WorkspaceInstance {
    pub(super) fn window_ready(window: &Window, cx: &mut App) {
        let Some(instance) = cx.try_global::<Self>() else {
            return;
        };
        let activations = instance.activations.clone();
        let handle = window.window_handle();
        cx.spawn(async move |cx| {
            while activations.recv().await.is_ok() {
                if handle
                    .update(cx, |_, window, cx| {
                        cx.activate(true);
                        window.activate_window();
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
