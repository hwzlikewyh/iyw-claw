//! 主程序、安装向导和发布检查共用的 cua-driver 清单。升级时同时核对 driver.rs 中的 macOS 签名。
//!
//! 安装向导在 `iyw-claw-installer/src/env_driver.cpp` 里保留同一份固定摘要，
//! 升级版本或归档时必须一并更新。

/// The pinned release.
pub const DRIVER_VERSION: &str = "0.87.0";

/// The file name of the executable inside every archive, without `.exe`.
pub const DRIVER_COMMAND: &str = "cua-driver";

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
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.87.0/cua-driver-rs-0.87.0-darwin-universal-binary.tar.gz",
        archive_sha256: "e76bb4bda0a75246a23b89bf8145975d622545f9a0c79b6e00ef2eba7d34a24d",
        executable_sha256: "05a72258b0dd58bcc2fca04f02f3e2506b3b87443b86494f0a6e256e3860b9f9",
    },
    DriverArtifact {
        platform: "darwin-x86_64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.87.0/cua-driver-rs-0.87.0-darwin-universal-binary.tar.gz",
        archive_sha256: "e76bb4bda0a75246a23b89bf8145975d622545f9a0c79b6e00ef2eba7d34a24d",
        executable_sha256: "05a72258b0dd58bcc2fca04f02f3e2506b3b87443b86494f0a6e256e3860b9f9",
    },
    DriverArtifact {
        platform: "linux-aarch64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.87.0/cua-driver-rs-0.87.0-linux-arm64-binary.tar.gz",
        archive_sha256: "3891e5b76ecb86f8247401942aecf3a82b31945206a0191abf8e8754fc104003",
        executable_sha256: "7f9c6ba7a48b3931a6209197173f4c61c4049e52c998396e322e3c213577183d",
    },
    DriverArtifact {
        platform: "linux-x86_64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.87.0/cua-driver-rs-0.87.0-linux-x86_64-binary.tar.gz",
        archive_sha256: "80206d5a4573f9f8ed033dcadb5b2ceb35fc0b74bfd3074756f609b5c8bed131",
        executable_sha256: "1f3b26a37d0c28bd5d565d567fce7d645bbc9c8dcb3f534addb1f0f791329d6e",
    },
    DriverArtifact {
        platform: "windows-aarch64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.87.0/cua-driver-rs-0.87.0-windows-arm64-binary.zip",
        archive_sha256: "eb7b1fbc833bce6b3f945f1b87991db46761fc86867047ee725ef019e38ffcad",
        executable_sha256: "186b563a94a6f1522f86ee9c6909d41dc08c6b9fcdb1bd75d29ed48029031754",
    },
    DriverArtifact {
        platform: "windows-x86_64",
        url: "https://github.com/trycua/cua/releases/download/cua-driver-rs-v0.87.0/cua-driver-rs-0.87.0-windows-x86_64-binary.zip",
        archive_sha256: "5a0ceb799f8d7660f9479e47ade86c0c8b255886147d075bcec2581b87d63f78",
        executable_sha256: "4b90fd6bd42090d3fe168d0f9831f43144c51302d6c60ddf6b0054be649f9d57",
    },
];
