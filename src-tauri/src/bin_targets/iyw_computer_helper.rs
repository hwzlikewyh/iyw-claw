//! 独立服务端执行器的兼容入口；桌面端通过主程序内部参数执行。

use iyw_claw_lib::computer::entry::{HELPER_TARGET, HELPER_VERSION};
use iyw_claw_lib::computer::helper::run;
use iyw_claw_lib::computer::permission_request::request_permission;
use iyw_claw_lib::computer::protocol::REQUEST_PERMISSION_ARG;

fn main() {
    let mut args = std::env::args().skip(1);
    let argument = args.next();
    if argument.as_deref() == Some("--version") {
        println!("iyw-computer-helper {}", HELPER_VERSION);
        return;
    }
    if argument.as_deref() == Some("--identity") {
        println!(
            "{}",
            serde_json::json!({"version": HELPER_VERSION,
            "source": iyw_claw_lib::computer::protocol::SOURCE_FINGERPRINT,
            "target": HELPER_TARGET})
        );
        return;
    }
    if argument.as_deref() == Some(REQUEST_PERMISSION_ARG) {
        std::process::exit(request_permission(args.next().as_deref()));
    }
    std::process::exit(run());
}
