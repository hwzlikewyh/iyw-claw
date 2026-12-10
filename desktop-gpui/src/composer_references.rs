use super::*;
use gpui_kit::component::input::InlineToken;

#[derive(Clone)]
pub(super) enum Candidate {
    Skill(Choice),
    Command(String),
    Link(String, String),
    File(String, bool),
    Artifact(crate::project_reference::Choice),
    Knowledge,
}
impl Candidate {
    pub(super) fn label(&self) -> &str {
        match self {
            Self::Skill(s) => s.label(),
            Self::Artifact(a) => &a.label,
            Self::Knowledge => "选择知识库内容",
            Self::Command(s) | Self::Link(s, _) | Self::File(s, _) => s,
        }
    }
    pub(super) fn apply(
        self,
        s: &mut Workspace,
        w: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Result<(), String> {
        match self {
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
                let path = std::path::Path::new(&project.path)
                    .join(&label)
                    .to_string_lossy()
                    .into_owned();
                s.insert_attachment(
                    &crate::attachment::Attachment {
                        id: uuid::Uuid::new_v4().to_string(),
                        name: label,
                        source: path.clone(),
                        path,
                        image: false,
                        directory,
                    },
                    w,
                    cx,
                );
                Ok(())
            }
            Self::Link(label, uri) => {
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
                choices.push(Candidate::Knowledge);
            }
            choices.extend(s.sessions.iter().map(|item| {
                let title = item
                    .title
                    .as_deref()
                    .filter(|t| !t.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("#{}", item.id));
                Candidate::Link(title, format!("iyw-claw://session/{}", item.id))
            }));
            choices.extend(s.agents.iter().map(|a| {
                Candidate::Link(a.name.clone(), format!("iyw-claw://agent/{}", a.agent_type))
            }));
        }
        self.suggestions.extra = choices
            .into_iter()
            .map(|c| {
                let key = c.label().to_lowercase();
                (c, key)
            })
            .collect();
    }
}
