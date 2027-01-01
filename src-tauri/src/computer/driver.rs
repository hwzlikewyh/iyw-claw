//! The pinned cua-driver release, and what the helper holds it to.
//!
//! cua-driver is downloaded into iyw-claw's binary cache, a directory the user —
//! and so any agent running as the user — can write to. On macOS the helper
//! runs it as a child that inherits the helper's TCC grants, which makes that
//! file the attack surface: replace it, and your code runs with Screen
//! Recording. So nothing about it is taken on trust from where it came from:
//!
//! * **The digests are ours.** The upstream release publishes `checksums.txt`
//!   and `release-manifest.json` next to the archives, and since 0.32.0 a
//!   Sigstore bundle for each, signed by trycua's release workflow — what
//!   upstream says, which the helper does not take at runtime. The archive
//!   and executable digests below were computed from the v0.87.0 release
//!   assets, once their bundles checked out against that workflow
//!   (`cd-rust-cua-driver.yml` at the release's tag), and are reviewed and
//!   signed with iyw-claw's own code.
//! * **On macOS the running image is checked, not the file.** The helper
//!   starts the driver suspended and checks the process that is about to run
//!   against the designated requirement, the per-architecture cdhash, the
//!   hardened-runtime flag and the entitlement list below, and only then lets
//!   it go (`helper::driver_proc`). A designated requirement alone pins the
//!   signer, not the build — every old or nightly build trycua ever signed
//!   satisfies it — which is what the cdhash is for.
//!
//! Upgrade the archive and executable digests in driver_release.rs together
//! with the macOS cdhashes here, and the copy the installer wizard keeps in
//! `iyw-claw-installer/src/env_driver.cpp`. The managed environment and update
//! center only install the release pinned for this application.

use crate::acp::error::AcpError;

#[path = "driver_release.rs"]
mod release;
pub use release::{DriverArtifact, DRIVER_ARTIFACTS, DRIVER_COMMAND, DRIVER_VERSION};

/// The key the driver is cached under in the binary cache: a sibling of the
/// agents' own directories, under a name no agent id can take (agent ids are
/// letters, digits, `-`, `_` and `.`), so clearing the driver's cache can
/// never clear an agent's.
pub const DRIVER_CACHE_ID: &str = "@cua-driver";

/// trycua's Team ID, which signs every macOS driver build.
pub const DRIVER_TEAM_ID: &str = "YCK386LBJ7";

/// The driver's signing identifier.
pub const DRIVER_SIGNING_ID: &str = "cua-driver";

/// The designated requirement every macOS driver build satisfies: trycua's
/// Developer ID, identifier `cua-driver`. Copied from
/// `codesign -d -r- cua-driver`.
pub const DRIVER_DESIGNATED_REQUIREMENT: &str = "identifier \"cua-driver\" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] /* exists */ and certificate leaf[field.1.2.840.113635.100.6.1.13] /* exists */ and certificate leaf[subject.OU] = YCK386LBJ7";

/// The code-directory hashes of the pinned build, one per architecture of the
/// universal binary (`codesign -dv --arch <arch>`). The running image must be
/// one of these.
pub const DRIVER_CDHASHES: &[&str] = &[
    // arm64
    "757c4c9a77927b98daff367d3469ae6a12a66723",
    // x86_64
    "8f33f55324ae0231f56b8ae450cb5d44079e219e",
];

/// Exactly the entitlements the pinned build carries, and must carry: Apple
/// Events (its `osascript`-backed routes) and screen capture. A build that
/// adds anything is not the build that was reviewed.
pub const DRIVER_ENTITLEMENTS: &[&str] = &[
    "com.apple.security.automation.apple-events",
    "com.apple.security.device.screen-capture",
];

/// Entitlements none of iyw-claw's executables — iyw-claw, the helper, the driver —
/// may carry. Each one lets another process of the same user put code inside
/// the one that has it: a library it did not sign, a `DYLD_*` variable, a
/// debugger. On the driver or the helper that code would run with their TCC
/// grants; on iyw-claw it would run as the process the helper trusts.
pub const DENIED_ENTITLEMENTS: &[&str] = &[
    "com.apple.security.cs.disable-library-validation",
    "com.apple.security.cs.allow-dyld-environment-variables",
    "com.apple.security.cs.allow-unsigned-executable-memory",
    "com.apple.security.cs.disable-executable-page-protection",
    "com.apple.security.cs.debugger",
    "com.apple.security.get-task-allow",
];

/// This platform's pinned download, or `None` where cua-driver ships none.
pub fn artifact_for_current_platform() -> Option<&'static DriverArtifact> {
    let platform = crate::acp::registry::current_platform();
    DRIVER_ARTIFACTS.iter().find(|a| a.platform == platform)
}

/// Whether `entitlements` (the keys set to `true`) are exactly the pinned
/// driver's: nothing denied, nothing missing, nothing extra.
pub fn driver_entitlements_ok<S: AsRef<str>>(entitlements: &[S]) -> Result<(), String> {
    let mut have: Vec<&str> = entitlements.iter().map(AsRef::as_ref).collect();
    have.sort_unstable();
    have.dedup();
    if let Some(denied) = have.iter().find(|e| DENIED_ENTITLEMENTS.contains(e)) {
        return Err(format!("the driver carries the entitlement {denied}"));
    }
    let mut want: Vec<&str> = DRIVER_ENTITLEMENTS.to_vec();
    want.sort_unstable();
    if have != want {
        return Err(format!(
            "the driver's entitlements are {have:?}, not the pinned {want:?}"
        ));
    }
    Ok(())
}

/// Held across every change to the cached driver files — a download for a
/// helper that is starting, one a person asked for from Settings, a removal —
/// so that none of them finds the files half made by another.
static FILES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Download (or find in the cache) the pinned driver for this platform, and
/// return its path.
///
/// The archive digest is checked before anything is unpacked. The executable
/// digest is the helper's to check, before every launch — this function runs
/// in iyw-claw, and a check made here would be a check of a file an agent can
/// replace a moment later.
pub async fn ensure_driver(on_progress: impl Fn(&str)) -> Result<std::path::PathBuf, AcpError> {
    let artifact = artifact_for_current_platform().ok_or_else(|| {
        AcpError::DownloadFailed(format!(
            "cua-driver has no release for {}",
            crate::acp::registry::current_platform()
        ))
    })?;
    let _files = FILES.lock().await;
    if cfg!(feature = "tauri-runtime") {
        let path = managed_driver_path().ok_or_else(|| {
            AcpError::DownloadFailed("电脑操作驱动不可用，请在更新中心检查系统组件".into())
        })?;
        super::driver_cache::verify(&path, artifact.executable_sha256)?;
        return Ok(path);
    }
    super::driver_cache::ensure(artifact, on_progress).await
}

/// Throw every cached driver away, so the next [`ensure_driver`] downloads
/// the pinned one again: for a cached file the helper refused (a corrupted
/// download, or one someone replaced), and for a person removing the driver.
pub async fn forget_cached_driver() -> Result<(), AcpError> {
    let _files = FILES.lock().await;
    if cfg!(feature = "tauri-runtime") {
        return Err(AcpError::DownloadFailed(
            "cua-driver 由安装环境统一管理，请从环境管理中移除组件".into(),
        ));
    }
    let path = super::driver_cache::cached_path();
    if path.is_file() {
        std::fs::remove_file(path).map_err(|e| AcpError::DownloadFailed(e.to_string()))?;
    }
    Ok(())
}

/// The driver releases in the cache, newest first.
pub fn installed_driver_versions() -> Result<Vec<String>, AcpError> {
    Ok(cached_driver_path()
        .map(|_| vec![DRIVER_VERSION.to_string()])
        .unwrap_or_default())
}

/// Where the pinned release's executable is, when it is in the cache.
pub fn cached_driver_path() -> Option<std::path::PathBuf> {
    if cfg!(feature = "tauri-runtime") {
        return managed_driver_path();
    }
    let path = super::driver_cache::cached_path();
    path.is_file().then_some(path)
}

fn managed_driver_path() -> Option<std::path::PathBuf> {
    (crate::managed_environment::component_version(DRIVER_COMMAND).as_deref()
        == Some(DRIVER_VERSION))
    .then(|| crate::managed_environment::entrypoint(DRIVER_COMMAND, DRIVER_COMMAND))
    .flatten()
}
