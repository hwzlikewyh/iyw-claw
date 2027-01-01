mod build_computer;

fn main() {
    build_computer::export_identity();
    export_target_triple();

    #[cfg(feature = "tauri-runtime")]
    {
        let windows = tauri_build::WindowsAttributes::new()
            .app_manifest(include_str!("windows/application.manifest"));
        tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
            .expect("Tauri build failed");
        link_windows_test_manifest();
    }
}

fn export_target_triple() {
    let target = std::env::var("TARGET").expect("Cargo TARGET is unavailable");
    println!("cargo:rustc-env=IYW_CLAW_TARGET_TRIPLE={target}");
}

#[cfg(feature = "tauri-runtime")]
fn link_windows_test_manifest() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }

    let dependency = "/MANIFESTDEPENDENCY:type='win32' \
        name='Microsoft.Windows.Common-Controls' version='6.0.0.0' \
        processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'";
    println!("cargo:rustc-link-arg={dependency}");
}
