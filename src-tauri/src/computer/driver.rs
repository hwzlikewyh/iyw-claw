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
//!   and executable digests below were computed from the v0.73.7 release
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
//! Upgrading the driver is a code change to this file: new digests, new
//! cdhashes, reviewed like any other. The managed environment prepares this
//! pinned release at startup. Settings repairs it through the environment
//! transaction; it never lets a person choose another release.

use crate::acp::error::AcpError;

/// The pinned release.
pub const DRIVER_VERSION: &str = "0.73.7";

/// The file name of the executable inside every archive, without `.exe`.
pub const DRIVER_COMMAND: &str = "cua-driver";

/// The key the driver is cached under in the binary cache: a sibling of the
/// agents' own directories, under a name no agent id can take (agent ids are
/// letters, digits, `-`, `_` and `.`), so clearing the driver's cache can
/// never clear an agent's.
pub const DRIVER_CACHE_ID: &str = "@cua-driver";

/// One platform's download, and the digests it must match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DriverArtifact {
    /// `registry::current_platform()` spelling.
    pub platform: &'static str,
    pub url: &'static str,
    /// Hex SHA-256 of the archive, checked before it is unpacked.
    pub archive_sha256: &'static str,
    /// Hex SHA-256 of the executable inside it, checked before every launch.
    pub executable_sha256: &'static str,
}

/// macOS ships one universal binary for both architectures: the archive
/// without `CuaDriver.app`, which iyw-claw does not use (the helper, not a
/// LaunchServices-launched app, is the TCC principal here).
pub const DRIVER_ARTIFACTS: &[DriverArtifact] = &[
    DriverArtifact {
        platform: "darwin-aarch64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.73.7/cua-driver-rs-0.73.7-darwin-universal-binary.tar.gz",
        archive_sha256: "5a20e20d1decb87a411edbc9bacc5da3496761abd09033a50fba56fe5876c9b9",
        executable_sha256: "3bca0ed6c628c17e58d0d4fdb14b9a73defdc573994da4aac02513b80e773b05",
    },
    DriverArtifact {
        platform: "darwin-x86_64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.73.7/cua-driver-rs-0.73.7-darwin-universal-binary.tar.gz",
        archive_sha256: "5a20e20d1decb87a411edbc9bacc5da3496761abd09033a50fba56fe5876c9b9",
        executable_sha256: "3bca0ed6c628c17e58d0d4fdb14b9a73defdc573994da4aac02513b80e773b05",
    },
    DriverArtifact {
        platform: "linux-aarch64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.73.7/cua-driver-rs-0.73.7-linux-arm64-binary.tar.gz",
        archive_sha256: "78fb9aa5808d9957a5d2fa1f6d65bd490ca1a724806760a71d38c51afd26d680",
        executable_sha256: "9e296f0996c66161cf81fd17ef55050de02f7447de01401c0f4a878d501680df",
    },
    DriverArtifact {
        platform: "linux-x86_64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.73.7/cua-driver-rs-0.73.7-linux-x86_64-binary.tar.gz",
        archive_sha256: "dd1fe766084961b7b13117b87321d7fc501ace870eb2d50330ef94921ba1081e",
        executable_sha256: "e27a60e854946d242adb176f249929ba142d81dfbfeb434aee0248927b50cd25",
    },
    DriverArtifact {
        platform: "windows-aarch64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.73.7/cua-driver-rs-0.73.7-windows-arm64-binary.zip",
        archive_sha256: "61699be20963de8b535d60717da7c5205e416656da2d4e112dd13ccf46590190",
        executable_sha256: "a5347f729c59f60bce890511d5f0a8bda6864a66c130a554d1d4e75b742640d8",
    },
    DriverArtifact {
        platform: "windows-x86_64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.73.7/cua-driver-rs-0.73.7-windows-x86_64-binary.zip",
        archive_sha256: "6c631eabe1504c613d16567a2df245c441a7f37f11ca7818416e5085f9b2d8c3",
        executable_sha256: "343d6e7667e2851e3c914c43bbdc9589220c9369e686665595c49f868e185042",
    },
];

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
    "017597b1e78b153db70e57da5d1673a6f09ac70c",
    // x86_64
    "f5f509ca00469d35517cab7ade341f84cf94c9b3",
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
            AcpError::DownloadFailed("电脑操作组件缺失或版本不匹配，请修复应用环境后重试".into())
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
