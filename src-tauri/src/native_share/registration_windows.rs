use iyw_share_core::{invalid, Result};
use std::{path::Path, process::Command, time::Duration};
use windows::{
    core::{factory, Interface, Type},
    ApplicationModel::{AppInfo, IAppInfoStatics, IPackageStatics, Package},
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
    },
};

const CREATE_NO_WINDOW: u32 = 0x08000000;
const STATUS_TIMEOUT: Duration = Duration::from_secs(15);
const STATUS_POLL_INTERVAL: Duration = Duration::from_millis(50);
const REGISTER_TIMEOUT: Duration = Duration::from_secs(60);
static REGISTRATION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn command(root: &Path) -> Result<Command> {
    use std::os::windows::process::CommandExt;
    let script = root.join("register.ps1");
    if !script.is_file() {
        return Err(invalid("当前安装包没有系统分享注册组件"));
    }
    let system_root =
        std::env::var_os("SystemRoot").ok_or_else(|| invalid("无法定位系统 Windows PowerShell"))?;
    let executable = Path::new(&system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut command = Command::new(executable);
    command
        .env_remove("PSModulePath")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(script)
        .creation_flags(CREATE_NO_WINDOW);
    Ok(command)
}

const RESTRICTED_POWERSHELL: i32 = 24;
const MAIN_FAMILY: &str = "IywAssistant.Desktop_yvw4kk77tj4e6";

struct Runtime;

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::WinRT::RoUninitialize() };
    }
}

// 短期工作线程退出 WinRT 后，Windows.ApplicationModel.dll 可能卸载。
// 每次检查在当前 apartment 获取工厂，不跨 RoUninitialize 复用静态 Current 缓存。
fn current_package() -> windows::core::Result<Package> {
    let statics = factory::<Package, IPackageStatics>()?;
    let mut value = std::ptr::null_mut();
    // SAFETY: 工厂在调用期间有效，按 IPackageStatics::Current 的 ABI 接管成功返回的引用。
    unsafe {
        (statics.vtable().Current)(statics.as_raw(), &mut value).ok()?;
        Type::from_abi(value)
    }
}

fn current_app() -> windows::core::Result<AppInfo> {
    let statics = factory::<AppInfo, IAppInfoStatics>()?;
    let mut value = std::ptr::null_mut();
    // SAFETY: IAppInfoStatics::Current 返回 AppInfo，失败时不读取输出，不缓存工厂。
    unsafe {
        (statics.vtable().Current)(statics.as_raw(), &mut value).ok()?;
        Type::from_abi(value)
    }
}

fn current_identity(root: &Path) -> std::result::Result<bool, Box<dyn std::error::Error>> {
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("config.json"))?)?;
    if config["receiver"] != "main" || config["signed"] != true {
        return Ok(false);
    }
    // 已经由 UI 线程初始化为 STA 时沿用当前 apartment，只释放本次持有的引用。
    let _runtime = match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        Ok(()) => Some(Runtime),
        Err(error) if error.code() == RPC_E_CHANGED_MODE => None,
        Err(error) => return Err(error.into()),
    };
    let package = current_package()?;
    let identity = package.Id()?;
    let version = identity.Version()?;
    let actual = format!(
        "{}.{}.{}.{}",
        version.Major, version.Minor, version.Build, version.Revision
    );
    let app = root.parent().ok_or_else(|| invalid("缺少主程序目录"))?;
    let registered = package.EffectiveExternalPath()?.to_string();
    if identity.FamilyName()?.to_string() != MAIN_FAMILY
        || current_app()?.AppUserModelId()?.to_string() != format!("{MAIN_FAMILY}!Share.Hub")
        || config["publisher"] != identity.Publisher()?.to_string()
        || config["packageVersion"] != actual
        || !package.Status()?.VerifyIsOK()?
        || app.canonicalize()? != Path::new(&registered).canonicalize()?
    {
        return Ok(false);
    }
    let installed = package.InstalledPath()?.to_string();
    Ok(verify_resources(root, app, Path::new(&installed))?)
}

// 与 native-share/windows/share-resources.ps1 中的资源清单保持一致。
fn resource_names() -> Vec<String> {
    const SCALES: [u32; 5] = [100, 125, 150, 200, 400];
    const SIZES: [u32; 5] = [16, 24, 32, 48, 256];
    let mut names = vec!["resources.pri".to_owned()];
    for scale in SCALES.into_iter().skip(1) {
        names.push(format!("resources.scale-{scale}.pri"));
    }
    for size in [44, 150] {
        let base = format!("Assets/Square{size}x{size}Logo");
        names.push(format!("{base}.png"));
        for scale in SCALES {
            names.push(format!("{base}.scale-{scale}.png"));
        }
    }
    for size in SIZES {
        for suffix in ["", "_altform-unplated"] {
            names.push(format!(
                "Assets/Square44x44Logo.targetsize-{size}{suffix}.png"
            ));
        }
    }
    names
}

fn resource_digest(path: &Path, expected: u64) -> Result<Option<[u8; 32]>> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let info = std::fs::symlink_metadata(path)?;
    if !info.is_file() || info.len() != expected || expected == 0 {
        return Ok(None);
    }
    let mut input = std::fs::File::open(path)?.take(expected.saturating_add(1));
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut input, &mut hash)?;
    Ok((size == expected).then(|| hash.finalize().into()))
}

fn verify_resources(source: &Path, app: &Path, installed: &Path) -> Result<bool> {
    for name in resource_names() {
        let registered = installed.join(&name);
        let size = std::fs::symlink_metadata(&registered)?.len();
        let Some(digest) = resource_digest(&registered, size)? else {
            return Ok(false);
        };
        if resource_digest(&app.join(&name), size)? != Some(digest)
            || resource_digest(&source.join(&name), size)? != Some(digest)
        {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn installed(root: &Path) -> bool {
    match current_identity(root) {
        Ok(true) => return true,
        Ok(false) => {}
        Err(error) => {
            let code = error
                .downcast_ref::<windows::core::Error>()
                .map(|e| e.code());
            tracing::debug!(target: "iyw_native_share", ?code, "checking registration via PowerShell after identity lookup failed");
        }
    }
    use std::process::Stdio;
    let Ok(mut command) = command(root) else {
        return false;
    };
    let Ok(mut child) = command
        .arg("-CheckOnly")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let started = std::time::Instant::now();
    while started.elapsed() < STATUS_TIMEOUT {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(STATUS_POLL_INTERVAL),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    tracing::warn!(target: "iyw_native_share", "native share status check did not complete");
    false
}

pub async fn register(root: &Path) -> Result<()> {
    let _guard = REGISTRATION.lock().await;
    let mut command = tokio::process::Command::from(command(root)?);
    command.kill_on_drop(true);
    let output = tokio::time::timeout(REGISTER_TIMEOUT, command.output())
        .await
        .map_err(|_| invalid("系统分享入口注册超时"))??;
    if output.status.code() == Some(RESTRICTED_POWERSHELL) {
        return Err(invalid(
            "PowerShell 处于受限语言模式，请使用新版签名安装向导修复 Windows 应用身份。",
        ));
    }
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        tracing::warn!(target: "iyw_native_share", code = ?output.status.code(), reason = %reason.trim(), "share package registration failed");
        return Err(invalid("系统分享入口注册失败，具体原因已记录在应用日志中"));
    }
    Ok(())
}
