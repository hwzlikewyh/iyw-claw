use super::*;
use crate::{
    motion::DialogLayout,
    native_dialog::NativeDialog,
    selector_data::{Model, Selection},
};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea};
use std::rc::Rc;
const MAX_MEMBERS: usize = 16;
#[path = "bot_dialog_fields.rs"]
mod fields;
#[path = "bot_roster.rs"]
mod roster;
#[path = "bot_group_form.rs"]
mod group_form;
#[path = "bot_profile_fields.rs"]
mod profile;
#[path = "bot_form_save.rs"]
mod save;
#[path = "bot_dialog_view.rs"]
mod view;
#[path = "bot_dialog_actions.rs"]
mod actions;
const STYLE: &str = "[Bot preferences]\n";
fn split_persona(value:&str) -> (&str,&str) {
    match value.rsplit_once(STYLE) {
        Some((role, style)) if role.is_empty() || role.ends_with("\n\n") => (role.trim_end(), style),
        _ => (value, ""),
    }
}
impl Form {
    fn combined_role(&self,cx:&App) -> String {
        let role = self.persona.read(cx).value();
        let prefs = self.style.read(cx).value();
        if prefs.trim().is_empty() {role.to_string()}
        else {format!("{}\n\n{STYLE}{}",role.trim_end(),prefs.trim())}
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Invite,
    Manage,
    Memory(i32),
    Replay(i32, i32),
    Profile(Option<i32>),
    Group(Option<i32>),
    Topic(i32),
    Options(i32, i32),
}
impl Mode {
    fn title(self) -> &'static str {
        match self {
            Self::Manage => "管理 Bot",
            Self::Memory(_) => "话题记忆",
            Self::Replay(..) => "编辑并重发",
            Self::Invite => "管理对话中的 Bot",
            Self::Profile(None) => "新建 Bot",
            Self::Profile(Some(_)) => "编辑 Bot",
            Self::Group(None) => "新建群聊",
            Self::Group(Some(_)) => "群组设置",
            Self::Topic(_) => "新建话题",
            Self::Options(_, _) => "调整成员的智能体设置",
        }
    }
}
pub(super) struct Form {
    mode: Mode,
    parent: Option<WeakEntity<Form>>,
    adding: Option<i32>,
    owner: WeakEntity<Workspace>,
    modal: Option<WeakEntity<NativeDialog>>,
    account: u64,
    name: Entity<InputState>,
    detail: Entity<InputState>,
    persona: Entity<TextareaState>,
    style: Entity<TextareaState>,
    fields_scroll: ScrollHandle,
    members_scroll: ScrollHandle,
    author: Option<i32>,
    enabled: bool,
    capabilities: Value,
    agent: String,
    folder: Option<i32>,
    picked: Option<String>,
    avatar: usize,
    model_id: String,
    extended: bool,
    model_request: u64,
    model_error: bool,
    members: Vec<i32>,
    reply: String,
    selected: Option<i32>,
    field_error: Option<(EntityId, String)>,
    pub(super) error: Option<String>,
    pub(super) saving: bool,
    options: Selection,
    models: Vec<Model>,
}
impl Workspace {
    pub(super) fn start_bot_form(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        if self.displayed_topic().is_none() {
            self.open_bot_page(w, cx);
        }
        self.bot_dialog(mode, w, cx);
    }
    pub(super) fn bot_options(
        &mut self,
        (topic, bot): (i32, Profile),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.bot_dialog(Mode::Options(topic, bot.id), w, cx);
    }
    pub(super) fn bot_dialog(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        if !self.home.account.profile.logged_in || self.bots.saving {
            return;
        }
        self.open_bot_form((mode, None), w, cx);
    }
    fn open_bot_form(
        &mut self,
        (mode, parent): (Mode, Option<WeakEntity<Form>>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = cx.weak_entity();
        let mut data = Form::new((mode, self, owner), w, cx);
        data.parent = parent;
        let form = cx.new(|cx| {
            data.bind_text_fields(w, cx);
            for input in [&data.persona,&data.style] {
                cx.subscribe(input, |_: &mut Form, _, event: &InputEvent, cx| {
                    if matches!(event,InputEvent::Change){cx.notify();}
                }).detach();
            }
            cx.observe(&data.owner.upgrade().unwrap(), |_: &mut Form, _, cx| cx.notify()).detach();
            data
        });
        let body = form.clone();
        let guard = form.downgrade();
        let dialog = self.open_native_dialog(
            (
                match mode {
                    Mode::Group(_) | Mode::Profile(_) => DialogLayout::BotForm,
                    Mode::Topic(_) => DialogLayout::BotTopic,
                    _ => DialogLayout::Standard,
                },
                mode.title(),
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|f| !f.read(cx).saving)),
            ),
            w,
            cx,
        );
        let api = self.api.clone();
        form.update(cx, |f, cx| {
            f.modal = Some(dialog.downgrade());
            if matches!(mode, Mode::Profile(None) | Mode::Group(None)) && self.bots.profiles.is_empty() {
                f.check_new_bot_features(api.clone(), cx);
            }
            if matches!(mode, Mode::Profile(_)) && f.extended && !f.agent.is_empty() {
                f.load_models(api.clone(), cx);
            }
            if matches!(mode, Mode::Options(..)) {
                f.load_models(api, cx)
            } else if matches!(mode, Mode::Replay(..)) {
                f.persona.update(cx, |state,cx|state.focus(w,cx));
            } else if !matches!(mode, Mode::Manage | Mode::Memory(_)) {
                f.name.update(cx, |state, cx| state.focus(w, cx));
            }
        });
    }
}
impl Form {
    fn new(
        (mode, s, owner): (Mode, &Workspace, WeakEntity<Workspace>),
        w: &mut Window,
        cx: &mut App,
    ) -> Self {
        let profile = match mode {
            Mode::Profile(Some(id)) | Mode::Options(_, id) => s.bots.profiles.iter().find(|b| b.id == id),
            _ => None,
        };
        let group = match mode {
            Mode::Group(Some(id)) => s.bots.groups.iter().find(|g| g.id == id),
            _ => None,
        };
        let selected = group
            .map(|g| g.selected_bot_id)
            .unwrap_or_else(|| s.bots.profiles.iter().find(|b| b.enabled).map(|b| b.id));
        let name = cx.new(|cx| InputState::new(w, cx));
        if mode == Mode::Invite {
            name.update(cx, |f, cx| f.set_placeholder("搜索 Bot 名称或智能体", w, cx));
        }
        let detail = cx.new(|cx| InputState::new(w, cx));
        let style = cx.new(|cx| TextareaState::new(w, cx));
        let persona = cx.new(|cx| TextareaState::new(w, cx));
        let title = profile.map(|b| &b.name).or_else(|| group.map(|g| &g.name)).cloned().unwrap_or_default();
        name.update(cx, |f, cx| f.set_value(title, w, cx));
        detail.update(cx, |f, cx| {
            f.set_value(
                profile.map_or_else(
                    || {
                        if mode == Mode::Group(None) {
                            "常规".to_owned()
                        } else {
                            String::new()
                        }
                    },
                    |b| b.description.clone(),
                ),
                w,
                cx,
            )
        });
        if let Some(b) = profile {
            let (role, prefs) = split_persona(&b.persona);
            persona.update(cx, |f, cx| f.set_value(role.to_owned(), w, cx));
            style.update(cx, |f, cx| f.set_value(prefs.to_owned(), w, cx));
        }
        if let Mode::Replay(topic, root) = mode {
            let content = s.bots.messages(topic).iter().find(|m| m.id == root);
            if let Some(m) = content {
                persona.update(cx, |f,cx| f.set_value(m.content.clone(), w, cx));
            }
        }
        let agent = profile
            .map(|b| &b.agent_type)
            .or_else(|| s.agents.iter().find(|a| a.enabled && a.available).map(|a| &a.agent_type))
            .cloned()
            .unwrap_or_default();
        let options = match (mode, profile) {
            (Mode::Options(topic, _), Some(b)) => s.bot_selection(topic, b),
            _ => Default::default(),
        };
        Self {
            mode,
            parent: None,
            adding: None,
            owner,
            modal: None,
            account: s.controls.epoch,
            name,
            detail,
            persona,
            style,
            fields_scroll: ScrollHandle::new(),
            members_scroll: ScrollHandle::new(),
            author: None,
            agent,
            enabled: profile.is_none_or(|b| b.enabled),
            capabilities: profile
                .map(|b| b.capabilities.clone())
                .unwrap_or_else(|| json!({"hostRead":true,"hostWrite":true,"terminal":true,"mcp":true})),
            extended: profile
                .map_or_else(|| s.bots.profiles.iter().any(|p| p.avatar.is_some()), |b| b.avatar.is_some()),
            avatar: profile
                .and_then(|p| p.avatar)
                .unwrap_or_else(|| usize::from(uuid::Uuid::new_v4().as_bytes()[0]) % avatar::FACES.len()),
            model_id: profile.and_then(|p| p.model_id.clone()).unwrap_or_default(),
            picked: None,
            model_request: 0,
            model_error: false,
            folder: s.projects.iter().find(|p| p.kind == "regular").map(|p| p.id),
            members: group
                .map(|g| g.members.iter().map(|m| m.bot.id).collect())
                .unwrap_or_else(|| selected.into_iter().collect()),
            reply: group.map_or_else(|| "selected".into(), |g| g.reply_mode.clone()),
            selected,
            field_error: None,
            error: None,
            saving: false,
            options,
            models: vec![],
        }
    }
    pub(super) fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx)
        }
    }
}
