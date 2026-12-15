mod member_session;
pub(super) mod member_workspace;
mod read;
mod replay;
mod rounds;
mod scheduled;
mod start;
mod transitions;

pub(crate) use read::pending_steps;
pub(crate) use rounds::RoundPlan;
pub(crate) use scheduled::is_scheduled;
pub use read::{get_active_runs, get_run_history};
pub use start::{start_run, StartRunInput};
pub(super) use transitions::stop_member_steps;
pub use transitions::{
    claim_step, complete_step, fail_step, mark_step_running, mark_step_waiting,
    record_step_progress, resume_step, stop_run,
};

pub(super) const MAX_HANDOFF_DEPTH: i32 = 24;
pub(super) const MAX_RUN_STEPS: usize = 64;

pub(super) fn validate_content(content: String) -> Result<String, crate::db::error::DbError> {
    let content = content.trim().to_string();
    if content.is_empty() || content.chars().count() > 20_000 {
        return Err(crate::db::error::DbError::Validation(
            "Bot group message must contain 1 to 20000 characters".into(),
        ));
    }
    Ok(content)
}
