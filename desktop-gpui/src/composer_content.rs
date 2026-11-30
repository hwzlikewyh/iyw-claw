use crate::scenario_content::{Skill, Variable};
use gpui_kit::component::input::InputContent;

#[derive(Clone)]
pub(crate) struct PromptDraft {
    pub content: InputContent,
    pub display: String,
    pub skill: Option<Skill>,
    pub plugin: Option<crate::composer_plugin::Plugin>,
    pub blocks: Vec<serde_json::Value>,
}
impl PromptDraft {
    pub fn plain(text: &str) -> Self {
        Self {
            content: text.into(),
            display: text.into(),
            skill: None,
            plugin: None,
            blocks: vec![serde_json::json!({"type":"text","text":text})],
        }
    }
    pub fn read(
        content: InputContent,
        (agent, attachments): (&str, &crate::attachment::Payloads),
    ) -> Result<Self, String> {
        let mut output = Self {
            content: content.clone(),
            display: String::new(),
            skill: None,
            plugin: None,
            blocks: vec![],
        };
        let mut cursor = 0;
        let mut missing = Vec::new();
        let mut knowledge = Vec::new();
        for span in content.tokens() {
            let range = span.range();
            output.both(&content.text()[cursor..range.start]);
            if let Some(selection) = crate::knowledge_data::Selection::read(span.token()) {
                knowledge.extend(selection.blocks()?);
            } else if let Some(file) = crate::attachment::Attachment::read(span.token()) {
                output.display.push_str(span.token().text());
                if file.image {
                    let block = attachments
                        .get(&file.id)
                        .ok_or("图片附件已失效，请重新添加")?;
                    output.blocks.push((**block).clone());
                } else {
                    output.text_block(&file.prompt());
                }
            } else if let Some(skill) = crate::composer_sources::LocalSkill::read(span.token()) {
                output.text_block(&format!(
                    "{}{}",
                    if agent == "codex" { "$" } else { "/" },
                    skill.id
                ));
                output.display.push_str(span.token().label());
            } else if let Some(plugin) = crate::composer_plugin::Plugin::read(span.token()) {
                output.display.push_str(span.token().label());
                output.plugin = Some(plugin);
            } else if let Some(skill) = Skill::from_token(span.token()) {
                output.text_block(&format!(
                    "{}{}",
                    if agent == "codex" { "$" } else { "/" },
                    skill.slug
                ));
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
        if let Some(first) = output.blocks.first_mut().filter(|b| b["type"] == "text") {
            first["text"] = first["text"]
                .as_str()
                .unwrap_or_default()
                .trim_start()
                .into();
        }
        if let Some(last) = output.blocks.last_mut().filter(|b| b["type"] == "text") {
            last["text"] = last["text"].as_str().unwrap_or_default().trim_end().into();
        }
        output
            .blocks
            .retain(|b| b["type"] != "text" || b["text"] != "");
        if let Some(plugin) = &output.plugin {
            output.blocks.insert(
                0,
                serde_json::json!({"type":"text","text":plugin.instruction()}),
            );
        }
        output.blocks.extend(knowledge);
        Ok(output)
    }
    fn text_block(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(last) = self.blocks.last_mut().filter(|v| v["type"] == "text") {
            let next = format!("{}{text}", last["text"].as_str().unwrap_or(""));
            last["text"] = next.into();
        } else {
            self.blocks
                .push(serde_json::json!({"type":"text","text":text}));
        }
    }
    fn both(&mut self, text: &str) {
        self.display.push_str(text);
        self.text_block(text);
    }
}
