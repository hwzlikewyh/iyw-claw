use crate::{composer_source_menu::Scope, composer_sources::LocalSkill, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    component::input::{InlineToken, InlineTokenSpan},
    *,
};
use serde_json::Value;
use std::collections::HashMap;

pub(crate) const PREFIX: &str = "composer-task:";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Goal,
    Loop,
}

impl Mode {
    pub fn of(id: &str) -> Option<Self> {
        match id.trim().trim_start_matches('/').to_ascii_lowercase().as_str() {
            "goal" => Some(Self::Goal),
            "loop" => Some(Self::Loop),
            _ => None,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Goal => "goal",
            Self::Loop => "loop",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Goal => "目标任务",
            Self::Loop => "循环任务",
        }
    }
    pub fn detail(self) -> &'static str {
        match self {
            Self::Goal => "围绕一个目标持续推进，直到完成或受阻",
            Self::Loop => "按指定条件或周期重复执行任务",
        }
    }
    pub fn icon(self) -> IconName {
        match self {
            Self::Goal => IconName::Focus,
            Self::Loop => IconName::RefreshCw,
        }
    }
    pub fn token(token: &InlineToken) -> Option<Self> {
        if let Some(id) = token.id().strip_prefix(PREFIX) {
            return Self::of(id);
        }
        Self::of(&LocalSkill::read(token)?.id)
    }
    pub fn draft(spans: &[InlineTokenSpan]) -> Option<Self> {
        spans.iter().rev().find_map(|s| Self::token(s.token()))
    }
}

struct Sent {
    mode: Mode,
    connection: String,
    generation: Option<i64>,
}

#[derive(Default)]
pub(crate) struct Tasks {
    pub(crate) background: u64,
    skills: Option<(Scope, Vec<String>)>,
    sent: HashMap<i32, Sent>,
}
impl Tasks {
    pub fn skills(&mut self, scope: Scope, ids: Vec<String>) {
        self.skills = Some((scope, ids));
    }
    pub fn options(&self, scope: Scope, commands: &[String]) -> Vec<(Mode, String)> {
        let skills = self.skills.as_ref().filter(|(key, _)| *key == scope);
        [Mode::Goal, Mode::Loop]
            .into_iter()
            .filter_map(|mode| {
                if commands.iter().any(|id| Mode::of(id) == Some(mode)) {
                    return Some((mode, format!("/{}", mode.id())));
                }
                let skill = skills?.1.iter().find(|id| Mode::of(id) == Some(mode))?;
                let prefix = if scope.agent == "codex" { '$' } else { '/' };
                Some((mode, format!("{prefix}{skill}")))
            })
            .collect()
    }
    pub fn forget(&mut self, chat: i32) {
        self.sent.remove(&chat);
    }
    pub fn accept(&mut self, chat: i32, connection: &str, mode: Option<Mode>) {
        self.forget(chat);
        if let Some(mode) = mode {
            self.sent.insert(chat, Sent { mode, connection: connection.to_owned(), generation: None });
        }
    }
    pub fn sync(&mut self, chat: i32, snapshot: &Value) {
        self.background = snapshot["runtime_task_activity"]["outstanding"].as_u64().unwrap_or(0);
        let Some(sent) = self.sent.get_mut(&chat) else { return };
        let current = snapshot["turn_generation"].as_i64();
        if snapshot["status"] != "prompting"
            || snapshot["connection_id"] != sent.connection
            || sent.generation.is_some() && sent.generation != current
        {
            self.forget(chat);
        } else {
            sent.generation = current;
        }
    }
}

impl Workspace {
    pub(crate) fn task_choices(&self) -> Vec<(Mode, String)> {
        self.tasks.options(Scope::of(self), &self.delivery.commands)
    }
    pub(crate) fn shown_task(&self, cx: &App) -> Option<(Mode, bool)> {
        if let Some(mode) = Mode::draft(self.draft.read(cx).tokens()) {
            return Some((mode, false));
        }
        let sent = self.tasks.sent.get(&self.selected.as_ref()?.id)?;
        (self.streaming && self.connection.as_ref() == Some(&sent.connection)).then_some((sent.mode, true))
    }
    pub(crate) fn select_composer_task(
        &mut self,
        invocation: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let id = invocation.strip_prefix(['/', '$']).ok_or("任务指令缺少调用前缀")?;
        let mode = Mode::of(id).ok_or("未知任务方式")?;
        let token = InlineToken::new(format!("{PREFIX}{}", mode.id()), invocation.to_owned())
            .with_label(mode.label());
        self.draft.update(cx, |q, cx| {
            let old = q.tokens().iter().find(|s| Mode::token(s.token()).is_some()).map(|s| s.range());
            let first = old.is_none();
            q.replace_range_with_token(old.unwrap_or(0..0), token, w, cx).map_err(|err| err.to_string())?;
            if first {
                q.replace(" ", w, cx);
            }
            q.focus(w, cx);
            Ok(())
        })
    }
    pub(crate) fn remove_task(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let token = self.draft.read(cx).tokens().iter().rev().find(|s| Mode::token(s.token()).is_some());
        if let Some(span) = token {
            let id = span.token().id().to_string();
            self.remove_composer_source(&id, w, cx);
        } else if let Some(chat) = &self.selected {
            self.tasks.forget(chat.id);
            self.draft.update(cx, |q, cx| q.focus(w, cx));
            cx.notify();
        }
    }
}
