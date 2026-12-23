// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(all(windows, not(target_vendor = "win7")))]
mod native_share_receiver;

fn main() {
    if let Err(error) = iyw_claw_lib::brand::initialize() {
        iyw_claw_lib::logging::emergency::write_event("brand_configuration", "error", "startup", Some(error));
        return;
    }
    iyw_claw_lib::brand::prepare_environment();
    if std::env::args_os().any(|value| value == "--installation-brand") {
        println!("{}", iyw_claw_lib::brand::describe());
        return;
    }
    if iyw_claw_lib::office_embedded::dispatch_early() {
        return;
    }
    if iyw_claw_lib::computer::entry::dispatch_early() {
        return;
    }
    if iyw_claw_lib::internal_xinghe_worker::dispatch_early() {
        return;
    }
    #[cfg(all(windows, not(target_vendor = "win7")))]
    if iyw_claw_lib::brand::id() == "iyw" && native_share_receiver::dispatch_early() {
        return;
    }
    iyw_claw_lib::logging::emergency::install_panic_hook();

    // When called as a git credential helper, handle it immediately and exit.
    // This avoids starting the full Tauri GUI runtime.
    if std::env::args_os().any(|a| a == "--credential-helper") {
        // Subprocess mode, before the desktop logging init in `run()`: install a
        // stderr-only subscriber so helper diagnostics aren't dropped, while
        // stdout stays the git credential protocol channel.
        let _log_guard = iyw_claw_lib::logging::init::init_stderr_only();
        iyw_claw_lib::git_credential::run_credential_helper();
        return;
    }

    // 桌面程序保持当前用户权限启动。需要创建 Windows sandbox 账户时，
    // 由 sandbox setup 流程按需请求权限，不让每次打开应用都触发 UAC。
    // 前端静态资源只嵌入最终二进制，仍在原启动阶段按需创建上下文。
    iyw_claw_lib::run_with_context(|| tauri::generate_context!())
}
