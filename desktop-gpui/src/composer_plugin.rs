use crate::{service::Service, workspace::Workspace};
use gpui_kit::{component::input::InlineToken, *};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub(crate) const PREFIX: &str = "plugin:";
#[path = "composer_plugin_skills.rs"]
mod skills;
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plugin {
    pub plugin_id: String,
    pub plugin_slug: String,
    pub version: String,
    pub label: String,
}
impl Plugin {
    pub(crate) fn read(token: &InlineToken) -> Option<Self> {
        serde_json::from_str(token.id().strip_prefix(PREFIX)?).ok()
    }
    pub(crate) fn instruction(&self) -> String {
        format!(
            "本次使用插件 {}（{}），请通过当前会话已授权的该插件能力处理以下任务。",
            self.label, self.plugin_slug
        )
    }
    fn valid(&self) -> bool {
        !self.plugin_id.is_empty()
            && self.plugin_id.len() <= 32
            && self.plugin_id.bytes().all(|b| b.is_ascii_digit())
            && !self.plugin_slug.is_empty()
            && self.plugin_slug.len() <= 200
            && !self.plugin_slug.contains("..")
            && self
                .plugin_slug
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            && !self.label.trim().is_empty()
            && self.label.chars().count() <= 240
            && !self.label.contains(['\r', '\n'])
            && !self.version.is_empty()
            && self.version.len() <= 100
    }
    pub(crate) fn prepare(
        &self,
        api: &Service,
        (conversation, agent, workspace): (i32, &str, &str),
    ) -> Result<(), String> {
        let mut view: Value = api.call(
            "plugin_preparation_get",
            json!({"input":{"marketSkillId":self.plugin_id,"conversationId":conversation}}),
        )?;
        self.check_installation(&view)?;
        if matches!(
            view["state"].as_str(),
            Some("permission_required" | "disabled")
        ) {
            let token = view["contextToken"]
                .as_str()
                .ok_or("插件授权上下文已失效")?;
            view=api.call("plugin_preparation_approve",json!({"input":{"marketSkillId":self.plugin_id,"conversationId":conversation,"contextToken":token}}))?;
            self.check_installation(&view)?;
        }
        if !matches!(view["state"].as_str(), Some("unchecked" | "legacy")) {
            return Err(format!(
                "插件尚未准备就绪，请在插件设置中检查配置（{}）",
                view["state"].as_str().unwrap_or("unknown")
            ));
        }
        skills::prepare(self, api, (agent, workspace))
    }
    fn check_installation(&self, view: &Value) -> Result<(), String> {
        if view["slug"] != self.plugin_slug || view["installedVersion"] != self.version {
            return Err("插件安装信息已变化，请重新选择".into());
        }
        Ok(())
    }
}
impl Workspace {
    pub(crate) fn open_composer_plugin(
        &mut self,
        id: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let plugin = self
            .draft
            .read(cx)
            .tokens()
            .iter()
            .find(|span| span.token().id() == id)
            .and_then(|span| Plugin::read(span.token()));
        if let Some(plugin) = plugin.filter(Plugin::valid) {
            self.reopen_plugin_panel(plugin, w, cx);
        }
    }

    pub(crate) fn insert_plugin(
        &mut self,
        plugin: Plugin,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !plugin.valid() {
            return Err("插件引用信息无效，请刷新插件列表".into());
        }
        if self.busy || self.pending {
            return Err("请等待本次提交完成后加入插件".into());
        }
        let previous = self
            .draft
            .read(cx)
            .tokens()
            .iter()
            .find(|span| Plugin::read(span.token()).is_some())
            .map(|span| span.range());
        let id = format!(
            "{PREFIX}{}",
            serde_json::to_string(&plugin).map_err(|e| e.to_string())?
        );
        let token =
            InlineToken::new(id, format!("[{}]", plugin.label)).with_label(plugin.label.clone());
        self.draft.update(cx, |input, cx| {
            input.focus(w, cx);
            if let Some(range) = previous {
                input
                    .replace_range_with_token(range, token, w, cx)
                    .map_err(|e| e.to_string())?;
            } else {
                input
                    .replace_with_token(token, w, cx)
                    .map_err(|e| e.to_string())?;
                input.replace(" ", w, cx);
            }
            Ok::<(), String>(())
        })?;
        cx.notify();
        Ok(())
    }
}
