use crate::{composer_sources::LocalSkill, workspace::Workspace};
use gpui_kit::*;

#[path = "composer_source_inventory.rs"]
mod inventory;
pub(crate) use inventory::{fetch, Choice, Kind};

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Scope {
    pub agent: String,
    pub path: Option<String>,
    pub conversation: Option<i32>,
    pub epoch: u64,
}
impl Scope {
    pub fn of(s: &Workspace) -> Self {
        Self {
            agent: s.selected.as_ref().map_or(s.agent.as_str(), |s| &s.agent_type).to_owned(),
            path: s
                .project
                .as_ref()
                .filter(|_| !s.home.independent || s.selected.is_some())
                .map(|p| p.path.clone()),
            conversation: s.selected.as_ref().map(|s| s.id),
            epoch: s.epoch,
        }
    }
}
impl Choice {
    pub fn insert(
        self,
        s: &mut Workspace,
        w: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Result<(), String> {
        match self {
            Self::Skill(skill) => insert_skill(s, &skill, w, cx),
            Self::Plugin(plugin) => {
                s.insert_plugin(plugin.clone(), w, cx)?;
                if !plugin.app_key.trim().is_empty() {
                    s.reopen_plugin_panel(plugin, w, cx);
                }
                Ok(())
            }
        }
    }
}
fn insert_skill(
    s: &mut Workspace,
    skill: &LocalSkill,
    w: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), String> {
    if crate::composer_task::Mode::of(&skill.id).is_some() {
        let prefix = if Scope::of(s).agent == "codex" { '$' } else { '/' };
        return s.select_composer_task(&format!("{prefix}{}",skill.id),w,cx);
    }
    let exists = s
        .draft
        .read(cx)
        .tokens()
        .iter()
        .any(|span| LocalSkill::read(span.token()).is_some_and(|v| v.id == skill.id));
    let token = skill.token(&Scope::of(s).agent)?;
    s.draft.update(cx, |input, cx| {
        input.focus(w, cx);
        if !exists {
            input.replace_with_token(token, w, cx).map_err(|e| e.to_string())?;
            input.replace(" ", w, cx);
        }
        Ok(())
    })
}
