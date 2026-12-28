use crate::{service::Service, workspace::Workspace, workspace_pages::Page};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        input::{InputContent, TextareaState},
        menu::{DropdownMenu, PopupMenuItem},
        v_flex, ActiveTheme, Disableable, Icon, Sizable,
    },
    prelude::FluentBuilder,
    *,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[path = "bot_avatar.rs"]
pub(crate) mod avatar;
#[path = "bot_composer.rs"]
mod composer;
#[path = "bot_dialog.rs"]
mod dialog;
#[path = "bot_events.rs"]
mod events;
#[path = "bot_files.rs"]
pub(crate) mod files;
#[path = "bot_history.rs"]
mod history;
#[path = "bot_toolbar.rs"]
mod toolbar;
use history::Catalog;
#[path = "bot_member_menu.rs"]
mod member_menu;
#[path = "bot_members.rs"]
mod members;
#[path = "bot_mentions.rs"]
mod mentions;
#[path = "bot_participants.rs"]
mod participants;
#[path = "bot_pending.rs"]
pub(crate) mod pending;
#[path = "bot_selectors.rs"]
mod selectors;
#[path = "bot_send.rs"]
mod send;
#[path = "bot_sidebar.rs"]
mod sidebar;
#[path = "bot_suggestions.rs"]
mod suggestions;
#[path = "bot_thread.rs"]
mod thread;
#[path = "bot_topic.rs"]
mod topic;
#[path = "bot_discussion.rs"]
mod discussion;
#[path = "bot_message_actions.rs"] mod actions;
#[path = "bot_delete.rs"] mod delete;

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Profile {
    pub id: i32,
    pub name: String,
    pub description: String,
    agent_type: String,
    pub(crate) avatar: Option<usize>,
    model_id: Option<String>,
    persona: String,
    pub enabled: bool,
    capabilities: Value,
}
#[derive(Clone, Deserialize)]
struct Member {
    bot: Profile,
    workspace: Option<MemberWorkspace>,
}
#[derive(Clone, Deserialize)]
struct MemberWorkspace {
    path: String,
    branch: Option<String>,
}
#[derive(Clone, Deserialize)]
struct Topic {
    id: i32,
    title: String,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Group {
    pub id: i32,
    conversation_id: Option<i32>,
    name: String,
    folder_path: String,
    reply_mode: String,
    selected_bot_id: Option<i32>,
    members: Vec<Member>,
    topics: Vec<Topic>,
}
impl Group {
    fn profiles(&self) -> Vec<Profile> {
        self.members.iter().map(|m| m.bot.clone()).collect()
    }
    fn contains(&self, id: i32) -> bool {
        self.members.iter().any(|m| m.bot.id == id)
    }
}
#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Message {
    id: i32,
    topic_id: i32,
    sender_kind: String,
    run_id: Option<i32>,
    bot_avatar: Option<usize>,
    bot_id: Option<i32>,
    bot_name: Option<String>,
    content: String,
    created_at: String,
    client_message_id: Option<String>,
}
#[derive(Default)]
struct Thread {
    rounds: Option<usize>,
    replaying: bool,
    editing: Option<i32>,
    topic: Option<i32>,
    messages: Vec<Message>,
    layout: Option<ListState>,
    request: Option<uuid::Uuid>,
    runs: Vec<Value>,
    loading: bool,
    dirty: bool,
    ready: bool,
    error: Option<String>,
    stopping: HashSet<i64>,
}
impl Thread {
    fn running(&self) -> bool {
        self.replaying || self.runs.iter().any(active)
    }
}
fn active(run: &Value) -> bool {
    matches!(run["state"].as_str(), Some("running" | "waiting"))
}

#[derive(Default)]
pub(crate) struct Bots {
    copied: Option<i32>,
    profiles: Vec<Profile>,
    groups: Vec<Group>,
    joined: Option<Group>,
    parent: Option<i32>,
    checked: bool,
    loading: bool,
    reload: bool,
    catalog_error: Option<String>,
    generation: u64,
    pub folded: HashSet<i32>,
    menu_target: Option<(&'static str, i32)>,
    chat: Thread,
    room: Thread,
    last_topic: Option<i32>,
    editing: Option<i32>,
    suggest: Option<usize>,
    suggestion_scroll: ScrollHandle,
    addressed: Vec<i32>,
    compact: bool,
    tight: bool,
    quick: Option<Result<Vec<crate::workspace_settings::quick_messages::Message>, String>>,
    pub(crate) inputs: HashMap<i32, Entity<TextareaState>>,
    recipients: HashMap<Option<i32>, Vec<Profile>>,
    outgoing: HashMap<i32, send::Outgoing>,
    preferences: HashMap<(i32, i32, String), crate::selector_data::Selection>,
    watch: Option<Task<()>>,
    pub(crate) cards: HashMap<pending::Target, crate::workspace_permission::Cards>,
    polling: bool,
    pub(crate) saving: bool,
    pub(crate) error: Option<String>,
}
impl Bots {
    fn group(&self, topic: i32) -> Option<&Group> {
        self.groups.iter().chain(self.joined.iter()).find(|g| g.topics.iter().any(|t| t.id == topic))
    }
    fn thread(&mut self, topic: i32) -> Option<&mut Thread> {
        [&mut self.chat, &mut self.room].into_iter().find(|t| t.topic == Some(topic))
    }
}
impl Workspace {
    pub(crate) fn bot_page_visible(&self) -> bool {
        matches!(self.page_view, Some((_, Page::Bot(_))))
    }
    pub(crate) fn reset_bots(&mut self) {
        if self.bot_page_visible() {
            self.page_view.take();
        }
        self.bots = Bots { generation: self.bots.generation + 1, ..Default::default() };
        self.rebuild_tree();
    }
    pub(crate) fn displayed_topic(&self) -> Option<i32> {
        match &self.page_view {
            Some((_, Page::Bot(topic))) => *topic,
            _ => None,
        }
    }
    pub(crate) fn sync_bots(&mut self, cx: &mut Context<Self>) {
        let id = self.tab_id();
        if self.bots.parent != id {
            self.bots.parent = id;
            self.bots.cards.clear();
            self.bots.joined = None;
            self.bots.chat = Default::default();
            self.bots.addressed.clear();
            self.bots.checked = false;
            self.bots.catalog_error = None;
            self.bots.error = None;
            self.bots.generation += 1;
            self.bots.loading = false;
            self.bots.reload = false;
        }
        if !self.visible || self.api.is_none() || !self.home.account.profile.logged_in {
            if self.bots.watch.is_some() {
                self.tree.changes.needs_refresh = true;
            }
            self.bots.watch = None;
            return;
        }
        if self.bots.watch.is_none() {
            self.watch_bots(cx);
            self.refresh_bots(cx);
        } else if !self.bots.checked && !self.bots.loading && self.bots.catalog_error.is_none() {
            self.refresh_bots(cx);
        }
        let topic = self.displayed_topic();
        if self.bots.room.topic != topic {
            self.bots.editing = None;
            self.bots.suggest = None;
            self.bots.cards.clear();
            self.bots.room = Thread { topic, ..Default::default() };
            if let Some(id) = topic {
                self.load_bot_tools(id, cx);
                self.read_thread(id, cx);
            }
        }
    }
    pub(crate) fn refresh_bots(&mut self, cx: &mut Context<Self>) {
        if self.bots.loading {
            self.bots.reload = true;
            return;
        }
        if self.api.is_none() {
            return;
        }
        self.bots.loading = true;
        let generation = self.bots.generation;
        let id = self.tab_id();
        self.run(
            cx,
            move |api| Catalog::load(api, id),
            move |s, result, cx| {
                if s.bots.generation != generation || s.tab_id() != id {
                    return;
                }
                s.bots.loading = false;
                if std::mem::take(&mut s.bots.reload) {
                    s.refresh_bots(cx);
                    return;
                }
                match result {
                    Ok(data) => s.apply_catalog(data, cx),
                    Err(message) => {
                        eprintln!("Bot 目录读取失败，存在关联会话={}", id.is_some());
                        s.bots.catalog_error = Some(message);
                        s.bots.checked = false;
                        s.rebuild_tree();
                    }
                }
            },
        );
    }
    fn apply_catalog(&mut self, data: Catalog, cx: &mut Context<Self>) {
        let topic = data.joined.as_ref().and_then(|g| g.topics.first()).map(|t| t.id);
        self.bots.profiles = data.profiles;
        self.bots.groups = data.groups;
        self.bots.joined = data.joined;
        self.update_bot_audience(&self.draft.read(cx).content(), cx);
        self.bots.checked = true;
        self.bots.catalog_error = None;
        self.rebuild_tree();
        if topic != self.bots.chat.topic {
            self.bots.chat = Thread { topic, ..Default::default() };
        }
        for id in [topic, self.displayed_topic()].into_iter().flatten() {
            self.read_thread(id, cx)
        }
    }
}
