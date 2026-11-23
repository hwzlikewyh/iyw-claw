use crate::scenario_content::{Skill, Variable};
use gpui_kit::component::input::InputContent;

#[derive(Clone)]
pub(crate) struct PromptDraft {
    pub content: InputContent,
    pub wire: String,
    pub display: String,
    pub skill: Option<Skill>,
}
impl PromptDraft {
    pub fn plain(text: &str) -> Self {
        Self {
            content: text.into(),
            wire: text.into(),
            display: text.into(),
            skill: None,
        }
    }
    pub fn read(content: InputContent, agent: &str) -> Result<Self, String> {
        let mut output = Self {
            content: content.clone(),
            wire: String::new(),
            display: String::new(),
            skill: None,
        };
        let mut cursor = 0;
        let mut missing = Vec::new();
        for span in content.tokens() {
            let range = span.range();
            output.both(&content.text()[cursor..range.start]);
            if let Some(skill) = Skill::from_token(span.token()) {
                output
                    .wire
                    .push_str(if agent == "codex" { "$" } else { "/" });
                output.wire.push_str(&skill.slug);
                if !skill.hidden {
                    output.display.push_str(span.token().label());
                }
                output.skill = Some(skill);
            } else {
                if let Some(variable) = Variable::from_token(span.token()) {
                    if variable.required && variable.value(span.token()).trim().is_empty() {
                        missing.push(variable.label);
                    }
                }
                output.both(span.token().text());
            }
            cursor = range.end;
        }
        output.both(&content.text()[cursor..]);
        if !missing.is_empty() {
            return Err(format!("请先填写场景中的必填项：{}", missing.join("、")));
        }
        Ok(output)
    }
    fn both(&mut self, text: &str) {
        self.wire.push_str(text);
        self.display.push_str(text);
    }
}
