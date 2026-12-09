use crate::scenario_content::{Skill, Variable};
use gpui_kit::component::input::InputContent;

#[derive(Clone)]
pub(crate) struct PromptDraft {
    pub content: InputContent,
    pub display: String,
    pub skill: Option<Skill>,
    pub plugins: Vec<crate::composer_plugin::Plugin>,
    pub blocks: Vec<serde_json::Value>,
}
impl PromptDraft {
    pub(crate) fn pending_display_blocks(
        &self,
        attachments: &crate::attachment::Payloads,
    ) -> Vec<serde_json::Value> {
        let mut blocks = Vec::new();
        let mut text = String::new();
        let mut cursor = 0;
        for span in self.content.tokens() {
            let range = span.range();
            text.push_str(&self.content.text()[cursor..range.start]);
            let token = span.token();
            if let Some(selection) = crate::knowledge_data::Selection::read(token) {
                let _ = selection;
            } else if let Some(file) = crate::attachment::Attachment::read(token) {
                if file.image {
                    flush_pending_text(&mut blocks, &mut text);
                    if let Some(image) = attachments.get(&file.id) {
                        blocks.push(serde_json::json!({
                            "type":"gpui_pending_image",
                            "name":file.name,
                            "mime_type":image["mime_type"],
                            "local_path":image["local_path"],
                            "uri":image["uri"]
                        }));
                    } else {
                        text.push_str(token.text());
                    }
                } else {
                    text.push_str(token.text());
                }
            } else if let Some(skill) = crate::composer_sources::LocalSkill::read(token) {
                text.push_str(token.label());
                let _ = skill;
            } else if let Some(plugin) = crate::composer_plugin::Plugin::read(token) {
                text.push_str(token.label());
                let _ = plugin;
            } else if crate::scenario_content::Skill::from_token(token)
                .is_some_and(|skill| !skill.hidden) {
                text.push_str(token.label());
            } else if crate::scenario_content::Skill::from_token(token).is_none() {
                text.push_str(token.text());
            }
            cursor = range.end;
        }
        text.push_str(&self.content.text()[cursor..]);
        flush_pending_text(&mut blocks, &mut text);
        if blocks.is_empty() {
            blocks.push(serde_json::json!({"type":"text","text":self.display}));
        }
        blocks
    }
    pub(crate) fn prepared_blocks(
        &self,
        api: &crate::service::Service,
        target: (i32, &str, &str),
    ) -> Result<Vec<serde_json::Value>, String> {
        let mut blocks = self.blocks.clone();
        for (index, plugin) in self.plugins.iter().enumerate() {
            let instruction = plugin.prepared_instruction(api, target)?;
            let first = blocks.get_mut(index).filter(|block| block["type"] == "text"
                && block["text"].as_str() == Some(plugin.instruction().as_str()))
                .ok_or("插件提示已变化，请重新选择插件后发送")?;
            first["text"] = instruction.into();
        }
        crate::attachment::wire_blocks(api, blocks)
    }
    pub fn plain(text: &str) -> Self {
        Self {
            content: text.into(),
            display: text.into(),
            skill: None,
            plugins: Vec::new(),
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
            plugins: Vec::new(),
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
                if let Some(block)=attachments.get(&file.id) {
                    output.blocks.push((**block).clone());
                } else if file.image {
                    return Err("图片附件已失效，请重新添加".into());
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
                if !output.plugins.iter().any(|p| p.plugin_id == plugin.plugin_id) {
                    output.plugins.push(plugin);
                }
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
        for plugin in output.plugins.iter().rev() {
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
fn flush_pending_text(blocks: &mut Vec<serde_json::Value>, text: &mut String) {
    if !text.is_empty() {
        blocks.push(serde_json::json!({"type":"text","text":std::mem::take(text)}));
    }
}
