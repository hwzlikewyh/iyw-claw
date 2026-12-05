use super::*;
use crate::workspace::Workspace;

impl Turn {
    pub(crate) fn completion_notice(
        &self,
        workspace: &Workspace,
        owner: WeakEntity<Workspace>,
        cx: &App,
    ) -> Div {
        let latest = workspace.history.len() > 0
            && std::ptr::eq(workspace.history.row(workspace.history.len() - 1).1, self);
        let busy =
            workspace.pending || workspace.busy || workspace.streaming || workspace.cards.waiting();
        let target = latest.then_some((owner, workspace.epoch, busy));
        crate::turn_completion::notice(self.outcome, target, cx)
    }
}
