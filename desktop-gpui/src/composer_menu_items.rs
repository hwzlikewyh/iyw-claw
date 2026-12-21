use super::*;
use crate::{composer_delivery::Behavior, workspace_settings::quick_messages::Message};
pub(super) const PLUGIN_MARKET_INDEX: usize = usize::MAX;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    File,
    Bot,
    Reference,
    Share,
    Knowledge,
    Delivery,
    Quick,
    Create,
    Task,
    Skill,
    Connector,
    Plugin,
}
impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Self::File => "附加文件",
            Self::Bot => "加入 Bot",
            Self::Reference => "引用项目内容",
            Self::Share => "共享窗口…",
            Self::Knowledge => "云端知识库…",
            Self::Delivery => "回复时发送",
            Self::Quick => "快捷消息",
            Self::Create => crate::home::builtin::title(),
            Self::Task => "任务方式",
            Self::Skill => "技能",
            Self::Connector => "连接器",
            Self::Plugin => "插件",
        }
    }
    pub fn icon(self) -> IconName {
        match self {
            Self::File => IconName::Paperclip,
            Self::Bot => IconName::MessageSquareText,
            Self::Reference => IconName::FolderSearch,
            Self::Share => IconName::Monitor,
            Self::Knowledge | Self::Skill => IconName::BookOpenText,
            Self::Delivery => IconName::Cog,
            Self::Quick => IconName::MessageSquareText,
            Self::Create => IconName::Sparkles,
            Self::Task => IconName::Workflow,
            Self::Connector => IconName::Link2,
            Self::Plugin => IconName::Boxes,
        }
    }
    pub fn has_children(self) -> bool {
        !matches!(self, Self::File | Self::Bot | Self::Reference | Self::Share | Self::Knowledge)
    }
    pub fn placeholder(self) -> &'static str {
        match self {
            Self::Skill => "搜索名称、ID 或描述…",
            Self::Connector => "搜索连接器",
            Self::Plugin => "搜索已安装插件",
            _ => "",
        }
    }
}
#[derive(Clone)]
pub(super) enum Action {
    Root(Section),
    Source(Choice),
    Quick(String),
    Create(&'static str),
    Delivery(Behavior),
    Task(String),
    Connector(String),
    Market,
    PluginMarket,
    ApplyConnectors,
}
#[derive(Clone)]
pub(super) struct Item {
    pub label: String,
    pub detail: String,
    pub key: String,
    pub icon: Option<IconName>,
    pub checked: Option<bool>,
    pub disabled: bool,
    pub action: Action,
}
impl Item {
    pub(super) fn plugin_market() -> Self {
        let mut item = Self::new("管理插件…", Action::PluginMarket);
        item.icon = Some(IconName::Settings);
        item
    }
    pub fn new(label: impl Into<String>, action: Action) -> Self {
        Self {
            label: label.into(),
            action,
            detail: String::new(),
            key: String::new(),
            icon: None,
            checked: None,
            disabled: false,
        }
    }
    fn source(choice: Choice) -> Self {
        let mut item = Self::new(choice.label(), Action::Source(choice.clone()));
        item.detail = choice.description().into();
        item.key = choice.slug().into();
        item.icon = Some(match choice {
            Choice::Skill(_) => IconName::Sparkles,
            Choice::Plugin(_) => IconName::Box,
        });
        item
    }
}
impl Action {
    pub fn apply(self, s: &mut Workspace, w: &mut Window, cx: &mut Context<Workspace>) -> Result<(), String> {
        match self {
            Self::Root(Section::Bot) => s.invite_bots(w, cx),
            Self::Root(Section::File) => s.pick_attachments(w, cx),
            Self::Root(Section::Reference) => s.open_project_reference(w, cx),
            Self::Root(Section::Knowledge) => s.open_knowledge(w, cx),
            Self::Root(Section::Share) => s.open_share_picker(w, cx),
            Self::Source(choice) => return choice.insert(s, w, cx),
            Self::Create(key) => return s.quick_create(key,w,cx),
            Self::Quick(text) => s.draft.update(cx, |q, cx| {
                q.focus(w, cx);
                q.replace(text, w, cx);
            }),
            Self::Delivery(behavior) => {
                behavior.save()?;
                s.delivery.behavior = behavior;
            }
            Self::Task(invocation) => return s.select_composer_task(&invocation, w, cx),
            Self::Market => s.open_page("连接器", "/native-market?section=connectors", w, cx),
            Self::PluginMarket => s.open_page("插件", "/native-market?section=plugins", w, cx),
            _ => {}
        };
        Ok(())
    }
}
pub(super) fn fetch(section: Section, api: &Service, scope: &Scope) -> Result<(Vec<Item>, Value), String> {
    if section == Section::Connector {
        let data: Value = api.call(
            "mcp_conversation_get",
            json!({"conversationId":scope.conversation,"agentType":scope.agent}),
        )?;
        return Ok((connectors::rows(&data), data));
    }
    let rows = match section {
        Section::Skill | Section::Plugin => {
            let kind = if section == Section::Skill { Kind::Skill } else { Kind::Plugin };
            crate::composer_source_menu::fetch(api, (kind, &scope.agent, scope.path.clone()))?
                .into_iter()
                .map(Item::source)
                .collect()
        }
        Section::Quick => api
            .call::<Vec<Message>>("quick_messages_list", json!({}))?
            .into_iter()
            .map(|m| Item::new(m.label().to_owned(), Action::Quick(m.content)))
            .collect(),
        _ => vec![],
    };
    Ok((rows, Value::Null))
}
impl Menu {
    pub fn sections(&self, cx: &App) -> Vec<Section> {
        use Section::*;
        let show_share = self.owner.upgrade().is_some_and(|s| s.read(cx).delivery.share_available);
        [File, Reference, Share, Knowledge, Bot, Delivery, Quick, Create, Task, Skill, Connector, Plugin]
            .into_iter()
            .filter(|s| match s {
                Share => show_share,
                Task => !self.task_items(cx).is_empty(),
                _ => true,
            })
            .collect()
    }
    fn task_items(&self, cx: &App) -> Vec<Item> {
        let Some(owner) = self.owner.upgrade() else { return vec![] };
        owner.read(cx).task_choices().into_iter().map(|(mode,invocation)|{
            let mut row = Item::new(mode.label(), Action::Task(invocation));
            row.detail = mode.detail().into();
            row.icon = Some(mode.icon());
            row
        })
        .collect()
    }
    pub fn visible_rows(&self, section: Section, cx: &App) -> Vec<Item> {
        match section {
            Section::Task => return self.task_items(cx),
            Section::Create => return crate::home::builtin::actions().map(|(key,icon,title,detail)|{
                let mut row=Item::new(title,Action::Create(key));
                row.detail=detail.into();
                row.icon=Some(icon);
                row
            }).collect(),
            Section::Delivery => {
                let selected = self.owner.upgrade().map(|s| s.read(cx).delivery.behavior);
                return Behavior::ALL
                    .into_iter()
                    .map(|b| {
                        let mut row = Item::new(b.label(), Action::Delivery(b));
                        row.checked = Some(Some(b) == selected);
                        row
                    })
                    .collect();
            }
            _ => {}
        }
        let data = self.data(section);
        let needle = self.query.read(cx).value().trim().to_lowercase();
        data.rows
            .iter()
            .flatten()
            .filter(|row| {
                needle.is_empty()
                    || [&row.label, &row.key]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&needle))
                    || (section != Section::Plugin && row.detail.to_lowercase().contains(&needle))
            })
            .cloned()
            .collect()
    }
    pub fn data(&self, section: Section) -> &Items {
        match section {
            Section::Skill => &self.skills,
            Section::Connector => &self.connectors,
            Section::Plugin => &self.plugins,
            _ => &self.quick,
        }
    }
}
