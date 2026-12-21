use super::*;
use gpui_kit::component::input::InlineToken;

#[derive(Clone)]
pub(super) enum Candidate {
    Skill(Choice),
    Bot(Option<crate::bot_groups::Profile>, String),
    Command(String),
    Link {
        label: String,
        uri: String,
        agent: String,
        detail: String,
    },
    File(String, bool),
    Artifact(crate::project_reference::Choice),
    Knowledge,
}
impl Candidate {
    fn session(item: &crate::service::Conversation) -> Self {
        let title = item
            .title
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .map(crate::user_message_copy::display_text)
            .unwrap_or_else(|| format!("#{}", item.id));
        Candidate::Link {
            label: title,
            uri: format!("iyw-claw://session/{}", item.id),
            agent: item.agent_type.clone(),
            detail: item
                .git_branch
                .clone()
                .filter(|branch| !branch.trim().is_empty())
                .unwrap_or_else(|| item.status.clone()),
        }
    }

    pub(super) fn label(&self) -> &str {
        match self {
            Self::Bot(Some(bot), _) => &bot.name,
            Self::Bot(None, _) => "所有人",
            Self::Skill(s) => s.label(),
            Self::Artifact(a) => &a.label,
            Self::Knowledge => "知识库",
            Self::File(path, _) => path.rsplit('/').next().unwrap_or(path),
            Self::Command(s) | Self::Link { label: s, .. } => s,
        }
    }
    pub(super) fn apply(
        self,
        s: &mut Workspace,
        w: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Result<(), String> {
        match self {
            Self::Bot(bot, _) => { s.mention_bot(bot, w, cx); Ok(()) }
            Self::Artifact(a) => {
                s.insert_attachment(&a.attachment(), w, cx);
                Ok(())
            }
            Self::Knowledge => {
                s.open_knowledge(w, cx);
                Ok(())
            }
            Self::Skill(skill) => skill.insert(s, w, cx),
            Self::Command(cmd) => {
                s.draft
                    .update(cx, |f, cx| f.replace(&format!("/{cmd} "), w, cx));
                Ok(())
            }
            Self::File(label, directory) => {
                let project = s.project.as_ref().ok_or("当前项目已关闭")?;
                let file = crate::project_reference::Choice {
                    path: std::path::Path::new(&project.path).join(&label),
                    label: label.rsplit('/').next().unwrap_or(&label).to_owned(),
                    directory,
                    conversation: None,
                };
                s.insert_attachment(&file.attachment(), w, cx);
                Ok(())
            }
            Self::Link { label, uri, .. } => {
                let escaped = label
                    .replace('\\', "\\\\")
                    .replace('[', "\\[")
                    .replace(']', "\\]");
                let token =
                    InlineToken::new(uri.clone(), format!("[@{escaped}]({uri})")).with_label(label);
                s.draft
                    .update(cx, |f, cx| f.replace_with_token(token, w, cx))
                    .map_err(|e| e.to_string())
            }
        }
    }
}
impl ComposerField {
    pub(super) fn load_references(&mut self, trigger: char, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let s = owner.read(cx);
        let mut choices = Vec::new();
        if trigger == '/' {
            if s.side_eligible() {
                choices.push(Candidate::Command("btw".into()));
            }
            for name in &s.delivery.commands {
                let name = name.trim_start_matches('/');
                if !name.is_empty()
                    && name != "using-superpowers"
                    && !(name == "btw" && s.side_eligible())
                {
                    choices.push(Candidate::Command(name.into()));
                }
            }
        } else {
            if s.api.is_some() && !s.pending && !s.busy {
                let mut available = s.bots.candidates();
                let joined = available.partition_point(|bot|s.bots.joined(bot.id));
                let invite = available.split_off(joined);
                choices.extend(available.into_iter().map(|bot| {
                    let agent = s.bot_agent(&bot);
                    Candidate::Bot(Some(bot),agent)
                }));
                if s.bots.participating() {
                    choices.push(Candidate::Bot(None,"全体成员".into()));
                }
                choices.extend(invite.into_iter().map(|bot| {
                    let detail = format!("加入并提及 · {}",s.bot_agent(&bot));
                    Candidate::Bot(Some(bot),detail)
                }));
                choices.push(Candidate::Knowledge);
            }
            choices.extend(s.sessions.iter().map(Candidate::session));
            choices.extend(s.agents.iter().map(|a| Candidate::Link {
                label: a.name.clone(),
                uri: format!("iyw-claw://agent/{}", a.agent_type),
                agent: a.agent_type.clone(),
                detail: a.description.clone().unwrap_or_default(),
            }));
        }
        self.suggestions.extra = choices
            .into_iter()
            .map(|c| {
                let key = match &c {
                    Candidate::Bot(Some(b), detail) => format!("bot {} {} {detail}", b.name,b.description).to_lowercase(),
                    Candidate::Bot(None, _) => "everyone 所有人".into(),
                    Candidate::Link {
                        label,
                        agent,
                        detail,
                        ..
                    } => format!("{label} {agent} {detail}").to_lowercase(),
                    _ => c.label().to_lowercase(),
                };
                (c, key)
            })
            .collect();
    }
}
