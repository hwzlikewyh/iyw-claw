use super::*;
use iyw_claw_lib::update::native;
#[cfg(windows)]
const HANDOFF_TIMEOUT: Duration = Duration::from_secs(21 * 60);

pub(super) fn blocker(delay: Duration) -> Result<Option<&'static str>, String> {
    let host = local::current().ok_or("未连接本机服务")?;
    let state = host.state.clone();
    local::invoke(
        &host,
        ("update_blocker", release::CHECK_TIMEOUT),
        async move { native::blocker(&state, delay).await },
    )
}

#[cfg(windows)]
async fn validate(
    state: &iyw_claw_lib::app_state::AppState,
    prepared: &download::Installer,
    intent: Intent,
) -> Result<(), String> {
    let prefs = native::settings(state).await?;
    let silent = intent == Intent::Silent;
    if silent && (!prefs.auto_check || !prefs.auto_download || !prefs.silent_auto_update) {
        return Err("update_blocked:disabled".into());
    }
    let reason = if silent {
        CheckReason::Automatic
    } else {
        CheckReason::Manual
    };
    let next = native::lookup(&prefs, reason)
        .await?
        .ok_or(download::OFFER_CHANGED)?;
    if !prepared.matches(&next) || (silent && prefs.suppresses(&next.version, next.required())) {
        return Err(download::OFFER_CHANGED.into());
    }
    if intent != Intent::Force {
        let idle = if silent {
            tasks::IDLE_DELAY
        } else {
            Duration::ZERO
        };
        if let Some(reason) = native::blocker(state, idle).await? {
            return Err(format!("update_blocked:{reason}"));
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn begin(
    prepared: Arc<download::Installer>,
    intent: Intent,
    percent: u32,
) -> Result<Option<iyw_claw_lib::update::native_package::Handoff>, String> {
    let host = local::current().ok_or("未连接本机服务")?;
    let state = host.state.clone();
    local::invoke(&host, ("perform_app_update", HANDOFF_TIMEOUT), async move {
        validate(&state, &prepared, intent).await?;
        let silent = intent == Intent::Silent;
        if !prepared.automatic() {
            if intent != Intent::Manual {
                return Err("需要手动打开向导".into());
            }
            std::process::Command::new(prepared.wizard())
                .spawn()
                .map_err(|e| e.to_string())?;
            return Ok(None);
        }
        if let Err(error) =
            iyw_claw_lib::update::digest::record_before_update(&state.data_dir).await
        {
            eprintln!("无法记录更新前的受管资源摘要：{}", error);
        }
        iyw_claw_lib::update::native_package::launch(prepared, silent, percent)
            .await
            .map(Some)
    })
}
