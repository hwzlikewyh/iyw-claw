use super::*;
use crate::{
    composer_source_menu::{Choice, Kind, Scope},
    composer_sources::LocalSkill,
    service::{Conversation, Project},
};
#[path = "market_connector_migration.rs"] mod migration;
const USE: &str = "用于当前对话";
#[derive(Default)]
pub(super) struct Reference {
    busy: Option<String>,
    error: Option<String>,
}
impl Reference {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
    pub(super) fn busy(&self) -> bool {
        self.busy.is_some()
    }
}
enum Ready {
    Insert(Choice),
    Migrate(Value),
    Connector(Project, Conversation, Result<Value, String>),
}
struct Request {
    scope: Scope,
    item: Item,
    session: Option<Conversation>,
    project: Option<Project>,
    directory: Option<crate::conversation_tools::DraftDirectory>,
    confirmed: Option<Value>,
}
impl Request {
    fn prepare(self, api: Service) -> Result<Ready, String> {
        api.require_account()?;
        match self.item.section {
            "connectors" => self.connector(&api),
            "plugins" => self.plugin(&api).map(Ready::Insert),
            _ => self.skill(&api).map(Ready::Insert),
        }
    }
    fn skill(&self, api: &Service) -> Result<Choice, String> {
        let snapshot: Value = api.call("skill_inventory_list", json!({"workspacePath":self.scope.path}))?;
        let rows = snapshot["skills"].as_array().ok_or("技能目录不可用")?;
        let skill = rows
            .iter()
            .find(|row| {
                !self.item.id.is_empty() && row["observations"].as_array().into_iter().flatten().any(|o| o["marketSkillId"] == self.item.id)
            })
            .or_else(|| {
                rows.iter().find(|row| {
                    row["skillId"] == self.item.slug && row["scope"] == self.item.local_scope.as_deref().unwrap_or("global") && !self.item.slug.is_empty()
                })
            })
            .ok_or("未找到已安装的技能，请刷新市场。")?;
        let id = skill["skillId"].as_str().ok_or("技能标识缺失")?;
        let enabled = skill["agentStates"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| v["agentType"] == self.scope.agent && v["actualEnabled"] == true);
        if !enabled {
            let result:Value=api.call("skill_activation_set",json!({"request":{
                "skillId":id,"scope":skill["scope"],"workspacePath":self.scope.path,"agentType":self.scope.agent,
                "enabled":true,"expectedRevision":snapshot["revision"],"syncMode":null
            }}))?;
            if result["actualEnabled"] != true || result["error"].is_string() {
                return Err(result["error"].as_str().unwrap_or("当前智能体未能启用技能。").into());
            }
        }
        let list: Value = api.call(
            "acp_list_agent_skills",
            json!({"agentType":self.scope.agent,"workspacePath":self.scope.path,"includeDisabled":true}),
        )?;
        let row = list["skills"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|v| {
                v["id"] == id && v["scope"] == skill["scope"] && v["enabled"] == true && list["supported"] == true
            })
            .ok_or("当前智能体无法使用该技能。")?;
        Ok(Choice::Skill(LocalSkill {
            id: id.into(),
            label: row["name"].as_str().unwrap_or(id).to_owned(),
            description: row["description"].as_str().unwrap_or_default().into(),
        }))
    }
    fn plugin(&self, api: &Service) -> Result<Choice, String> {
        let choices =
            crate::composer_source_menu::fetch(api, (Kind::Plugin, &self.scope.agent, self.scope.path.clone()))?;
        let mut plugin = choices
            .into_iter()
            .find_map(|choice| match choice {
                Choice::Plugin(p)
                    if p.plugin_id == self.item.id && self.item.installed.as_ref() == Some(&p.version) =>
                {
                    Some(p)
                }
                _ => None,
            })
            .ok_or("插件版本已变化，请刷新市场。")?;
        plugin.label = self.item.name.clone();
        let id = self.scope.conversation.ok_or("请先打开对话，再使用插件。")?;
        let view: Value = api.call(
            "plugin_preparation_get",
            json!({"input":{"conversationId":id,"marketSkillId":plugin.plugin_id}}),
        )?;
        plugin.require_ready(&view)?;
        plugin.prepare(api, (id, &self.scope.agent, self.scope.path.as_deref().unwrap_or_default()))?;
        Ok(Choice::Plugin(plugin))
    }
    fn connector(self, api: &Service) -> Result<Ready, String> {
        let data: Value = api.call(
            "mcp_conversation_get",
            json!({"conversationId":self.scope.conversation,"agentType":self.scope.agent}),
        )?;
        let choices = data["connectors"].as_array().ok_or("无法读取当前连接器")?;
        let choice = choices.iter().find(|v| v["id"] == self.item.id).ok_or("请先安装该连接器。")?;
        if choice["compatible"] != true {
            return Err(choice["reason"].as_str().unwrap_or("当前智能体不支持该连接器。").into());
        }
        let mut selected: Vec<String> =
            serde_json::from_value(data["selected"].clone()).map_err(|_| "无法读取已选连接器")?;
        if !selected.contains(&self.item.id) {
            selected.push(self.item.id)
        }
        let migration = choices
            .iter()
            .any(|c| c["requires_migration"] == true && selected.iter().any(|id| c["id"] == id.as_str()));
        if migration && self.confirmed.as_ref() != Some(&data) {
            return Ok(Ready::Migrate(data));
        }
        let path = if self.session.is_none() && self.project.is_none() {
            self.directory.map(|d| d.resolve(api)).transpose()?
        } else {
            None
        };
        let (p, chat) = api.prepare_conversation((self.project, path), self.session, self.scope.agent)?;
        let saved = api.call(
            "mcp_conversation_set",
            json!({"input":{"conversationId":chat.id,"revision":data["revision"],"selected":selected}}),
        );
        Ok(Ready::Connector(p, chat, saved))
    }
}
impl Market {
    pub(super) fn reference_button(&self, item: &Item, cx: &Context<Self>) -> Option<Button> {
        if !self.is_installed(item) {
            return None;
        }
        let item = item.clone();
        let key = item.route();
        Some(
            Button::new("market-reference")
                .ghost()
                .small()
                .accessibility_label(USE)
                .tooltip(USE)
                .icon(IconName::MessageSquareText)
                .loading(self.reference.busy.as_ref() == Some(&key))
                .disabled(self.reference.busy.is_some())
                .on_click(cx.listener(move |market, _, w, cx| {
                    cx.stop_propagation();
                    market.apply_reference((item.clone(), None), w, cx);
                })),
        )
    }
    pub(super) fn reference_notice(&self, cx: &Context<Self>) -> Option<Div> {
        self.reference
            .error
            .as_ref()
            .map(|message| div().text_sm().text_color(Colors::get(cx).danger()).child(message.clone()))
    }
    pub(super) fn apply_reference(
        &mut self,
        (item, confirmation): (Item, Option<(Scope, Value)>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(owner) = self.owner.upgrade() else { return };
        let s = owner.read(cx);
        if self.reference.busy.is_some() {
            return;
        }
        let scope = Scope::of(s);
        if confirmation.as_ref().is_some_and(|(previous, _)| previous != &scope)
            || s.busy
            || s.pending
            || scope.agent.is_empty()
        {
            self.reference.error = Some("请先选择可用的对话。".into());
            cx.notify();
            return;
        }
        let request = Request {
            scope: scope.clone(),
            item: item.clone(),
            session: s.selected.clone(),
            project: s.project.clone().filter(|_| scope.path.is_some()),
            directory: s.auxiliary.as_ref().and_then(|p| p.read(cx).draft_directory.clone()),
            confirmed: confirmation.map(|(_, data)| data),
        };
        let account = s.controls.epoch;
        let api = self.api.clone();
        self.reference.error = None;
        self.reference.busy = Some(item.route());
        cx.spawn_in(w, async move |market, cx| {
            let result = cx.background_executor().spawn(async move { request.prepare(api) }).await;
            let _ = market.update_in(cx, |m, w, cx| {
                m.reference.busy = None;
                cx.notify();
                let page = cx.entity().entity_id();
                let current = owner.read(cx);
                let matches = matches!(&current.page_view,Some((_,Page::Native(view))) if view.entity_id()==page);
                if !matches || current.controls.epoch != account || Scope::of(current) != scope {
                    return;
                }
                match result {
                    Ok(Ready::Migrate(data)) => m.ask_migration((item, scope, data), w, cx),
                    Ok(action) => {
                        // 市场退出后等输入框重新挂载，期间切换会话或账号则丢弃旧操作。
                        let draft = current.draft.entity_id();
                        owner.update(cx, |s, cx| {
                            s.page_request.take();
                            s.page_view.take();
                            cx.notify();
                        });
                        w.on_next_frame(move |w, cx| {
                            owner.update(cx, |s, cx| {
                                if s.controls.epoch != account || Scope::of(s) != scope
                                    || s.draft.entity_id() != draft || s.page_view.is_some()
                                {
                                    return;
                                }
                                if let Err(error) = insert(s, (item, action), w, cx) {
                                    use gpui_kit::component::{notification::Notification, WindowExt};
                                    w.push_notification(Notification::error(error), cx);
                                }
                            });
                        });
                    }
                    Err(error) => m.reference.error = Some(error),
                }
            });
        })
        .detach();
        cx.notify();
    }
}
fn insert(
    s: &mut Workspace,
    (item, ready): (Item, Ready),
    w: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), String> {
    if s.busy || s.pending {
        return Err("对话正在提交，请稍后重试。".into());
    }
    match ready {
        Ready::Insert(choice) => {
            s.draft.update(cx, |field, cx| {
                let end = field.content().text().len();
                field.set_selected_range(end..end, cx);
            });
            choice.insert(s, w, cx)?;
        }
        Ready::Connector(folder, chat, saved) => {
            let result = saved?;
            if !result["selected"].as_array().is_some_and(|ids| ids.iter().any(|v| v == item.id.as_str())) {
                return Err("未确认连接器已启用。".into());
            }
            if s.selected.is_none() {
                s.bind_editor_conversation(folder, chat, cx);
            }
            if item.local_scope.is_none() {
                s.draft.update(cx, |f, cx| {
                    f.focus(w, cx);
                    let end = f.content().text().len();
                    f.set_selected_range(end..end, cx);
                    f.replace(&format!("请在当前对话中使用 {} 连接器。", item.name), w, cx);
                });
            }
            if result["reconnect_required"] == true {
                s.status = "连接器已启用，重新连接会话后生效。".into();
            }
        }
        Ready::Migrate(_) => return Err("连接器仍需确认迁移。".into()),
    }
    cx.notify();
    Ok(())
}
