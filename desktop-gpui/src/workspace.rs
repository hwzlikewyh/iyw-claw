use crate::preview::Preview;
use crate::service::{Agent, Catalog, Conversation, Project, Service};
use gpui_kit::component::input::TextareaState;
use gpui_kit::*;
use std::collections::HashMap;

pub struct Workspace {
    pub(crate) bots: crate::bot_groups::Bots,
    pub(crate) panes: crate::conversation_panes::Panes,
    pub(crate) fork_available: bool,
    pub(crate) fork_pending: bool,
    pub(crate) network:crate::network_panel::Network,
    pub(crate) title_popover:crate::title_popover::TitlePopover,
    pub(crate) space_picker:crate::chrome_workspace_switch::SpacePicker,
    pub(crate) runtime_settings: Option<Entity<crate::workspace_settings::RuntimeEnvironment>>,
    pub(crate) settings_window: Option<crate::workspace_settings::SettingsWindow>,
    pub(crate) opening_settings: Option<(Entity<()>, &'static str)>,
    pub(crate) plugin_windows: Vec<(String, AnyWindowHandle)>,
    pub api: Option<Service>,
    pub(crate) update_check: Option<Entity<crate::update_dialog::UpdateCheck>>,
    pub projects: Vec<Project>,
    pub project: Option<Project>,
    pub agents: Vec<Agent>,
    pub agent: String,
    pub(crate) delivery:crate::composer_delivery::Delivery,
    pub(crate) tasks: crate::composer_task::Tasks,
    pub(crate) controls: crate::selector_state::Controls,
    pub(crate) session_usage: crate::session_usage::SessionUsage,
    pub(crate) side: crate::side_question::SideQuestions,
    pub(crate) conversation_share: Option<Entity<crate::conversation_share::Share>>,
    pub sessions: Vec<Conversation>,
    pub selected: Option<Conversation>,
    pub(crate) tree: crate::sidebar_tree::SidebarTree,
    pub draft: Entity<TextareaState>,
    pub(crate) tabs: crate::workspace_tabs::Tabs,
    pub(crate) attachments: crate::attachment::Payloads,
    pub(crate) uploading: bool,
    pub home: crate::home::Home,
    pub resize_focus: FocusHandle,
    pub history: crate::transcript::History,
    pub tail: crate::live_reply::LiveReply,
    pub before: usize,
    pub reading_history: bool,
    pub(crate) older_pending: bool,
    latest_request: u64,
    pub status: String,
    pub(crate) failure: crate::chat_failure::ChatFailure,
    pub pending: bool,
    pub busy: bool,
    pub streaming: bool,
    pub connection: Option<String>,
    pub(crate) snapshot_after: Option<u64>,
    pub(crate) preparation: Option<crate::session_preparation::Preparation>,
    pub cards: crate::workspace_permission::Cards,
    pub draw_activity_border: bool,
    pub can_send_draft: bool,
    pub activity_label: String,
    pub(crate) composer_activity: Entity<crate::composer_activity::Activity>,
    pub(crate) reply_artifacts: crate::reply_artifacts::Artifacts,
    pub visible: bool,
    pub(crate) frame_interval: std::rc::Rc<std::cell::Cell<std::time::Duration>>,
    pub watch: Option<Task<()>>,
    pub(crate) notifications: crate::task_notifications::HiddenWatch,
    pub preview: Option<Preview>,
    pub(crate) browser_downloads: crate::browser_downloads::Downloads,
    pub(crate) browser: Option<Entity<crate::browser_panel::Browser>>,
    pub(crate) hovered_tool: Option<crate::conversation_tools::Tool>,
    pub(crate) auxiliary: Option<Entity<crate::conversation_tools::ToolSurface>>,
    pub(crate) auxiliary_open: bool,
    pub picking_agent: bool,
    pub page_request: Option<Entity<()>>,
    pub(crate) page_view: Option<(String, crate::workspace_pages::Page)>,
    pub(crate) page_motion: crate::page_motion::PageMotion<crate::page_motion::WorkspacePage>,
    pub dialog_count: usize,
    pub native_dialogs: Vec<Entity<crate::native_dialog::NativeDialog>>,
    pub file_task: Option<Task<()>>,
    pub(crate) drafts: HashMap<i32, gpui_kit::component::input::InputContent>,
    pub(crate) epoch: u64,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new_view(false, window, cx)
    }
    pub(crate) fn new_view(pane: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::observe_app_preferences(cx);
        #[cfg(target_os="windows")]
        crate::desktop_brand::observe_scale(window,cx);
        #[cfg(target_os="windows")]
        if let Err(error)=crate::desktop_brand::apply(window,cx){eprintln!("设置品牌窗口图标失败：{error}");}
        crate::sidebar_session_menu::load_favorites(cx);
        crate::display_preferences::Display::load(cx);
        crate::appearance::Preferences::load().apply(window, cx);
        cx.observe_window_appearance(window, |_, w, cx| {
            let prefs = crate::appearance::Preferences::selected(cx);
            let mode = prefs.mode;
            if mode == crate::appearance::Appearance::System {
                prefs.apply(w, cx);
                cx.notify();
            }
        })
        .detach();
        let service = Service::local();
        let status = service
            .as_ref()
            .err()
            .cloned()
            .unwrap_or_else(|| "正在加载工作区…".into());
        let activity_owner=cx.weak_entity();
        let composer_activity=cx.new(|_|crate::composer_activity::Activity::new(activity_owner));
        let browser_downloads = crate::browser_downloads::Downloads::global(cx);
        let mut this = Self {
            bots: Default::default(),
            composer_activity,
            reply_artifacts:Default::default(),
            panes: crate::conversation_panes::Panes::new(pane),
            fork_available: false,
            fork_pending: false,
            network:Default::default(),
            title_popover:Default::default(),
            space_picker:Default::default(),
            runtime_settings: None,
            settings_window: None,
            opening_settings: None,
            plugin_windows: Vec::new(),
            api: service.ok(),
            update_check: None,
            projects: vec![],
            project: None,
            agents: vec![],
            agent: String::new(),
            delivery:crate::composer_delivery::Delivery::load(),
            tasks: Default::default(),
            controls: crate::selector_state::Controls::load(),
            session_usage: Default::default(),
            side: Default::default(),
            conversation_share: None,
            sessions: vec![],
            selected: None,
            tree: {
                let mut tree = crate::sidebar_tree::SidebarTree::default();
                tree.options = crate::appearance::Preferences::selected(cx).sidebar;
                tree
            },
            attachments: Default::default(),
            uploading: false,
            tabs: Default::default(),
            draft: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 9)
                    .submit_on_enter(true)
                    .placeholder("今天帮你做些什么？@ 引用对话文件，/ 调用技能与指令")
            }),
            home: crate::home::Home::restore_sidebar(window),
            resize_focus: cx.focus_handle(),
            draw_activity_border: false,
            can_send_draft: false,
            activity_label: String::new(),
            visible: window.is_visible(),
            frame_interval: crate::control_motion::track_display(window, cx),
            history: Default::default(),
            tail: Default::default(),
            before: 0,
            reading_history: false,
            older_pending: false,
            latest_request: 0,
            status,
            failure: Default::default(),
            pending: false,
            busy: false,
            streaming: false,
            connection: None,
            snapshot_after: None,
            preparation: None,
            cards: Default::default(),
            watch: None,
            notifications: Default::default(),
            preview: None,
            browser_downloads,
            browser: None,
            hovered_tool: None,
            auxiliary: None,
            auxiliary_open: false,
            picking_agent: false,
            page_request: None,
            page_view: None,
            page_motion: Default::default(),
            dialog_count: 0,
            native_dialogs: Vec::new(),
            file_task: None,
            drafts: HashMap::new(),
            epoch: 0,
        };
        let mut source_ids = Vec::new();
        cx.subscribe(
            &this.draft,
            move |s, draft, event: &gpui_kit::component::input::InputEvent, cx| {
                if matches!(event, gpui_kit::component::input::InputEvent::Change) {
                    let content = draft.read(cx).content();
                    s.bots.remember(s.tab_id(), content.text());
                    s.update_bot_audience(&content,cx);
                    let side = crate::side_question::parse(crate::side_question::command_text(&content)).is_some();
                    if !side { s.prepare_session(cx); }
                    let enabled = crate::composer_plugin::has_input(&content);
                    let next_sources: Vec<_> = content
                        .tokens()
                        .iter()
                        .filter(|span| crate::composer_sources::source(span.token()).is_some())
                        .map(|span| span.token().id().to_string())
                        .collect();
                    if s.can_send_draft != enabled || source_ids != next_sources || s.side.command != side {
                        s.side.command = side;
                        source_ids = next_sources;
                        s.can_send_draft = enabled;
                        cx.notify();
                    }
                } else if matches!(
                    event,
                    gpui_kit::component::input::InputEvent::Focus
                        | gpui_kit::component::input::InputEvent::Blur
                ) {
                    if matches!(event, gpui_kit::component::input::InputEvent::Focus) {
                        s.prepare_session(cx);
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        this.reload(cx);
        this.refresh_sharing_available(cx);
        cx.observe_window_activation(window, |s, window, cx| {
            s.frame_interval.set(crate::control_motion::stream_interval(window, cx));
            if window.is_window_active() {
                crate::motion::sync_system_preference(cx);
                if s.selected.is_none() && s.page_view.is_none() && s.dialog_count == 0 {
                    s.load_home(cx);
                }
            }
            window.refresh();
        })
        .detach();
        cx.observe_window_visibility(window, |this, visibility, window, cx| {
            this.visible = visibility.is_visible();
            this.sync_filter_timer(cx);
            if !this.visible {
                this.close_title_popover(window,cx);
                this.watch.take();
                this.preparation = None;
                this.tabs.recent = Default::default();
            } else if let (Some(id), Some(binding)) = (
                this.selected.as_ref().map(|s| s.id),
                this.connection.clone(),
            ) {
                this.observe(id, binding, cx);
            }
            this.sync_task_notifications(cx);
            this.show_required_update(window, cx);
            this.check_announcements(window, cx);
            cx.notify();
        })
        .detach();
        if !pane {
            if let Some(api)=this.api.clone(){crate::native_language::load(api,cx);}
            this.bind_browser_agent(window, cx);
            this.bind_settings_lifetime(window, cx);
            this.init_update_check(window, cx);
            this.watch_latency(cx);
            this.setup_account(window, cx);
        }
        this
    }

    pub fn run<T: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce(Service) -> Result<T, String> + Send + 'static,
        apply: impl FnOnce(&mut Self, Result<T, String>, &mut Context<Self>) + 'static,
    ) {
        let Some(api) = self.api.clone() else { return };
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { work(api) })
                .await;
            let _ = view.update(cx, |this, cx| {
                apply(this, result, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn remove_managed_conversation(
        &mut self,
        id: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_tab(Some(id), window, cx);
        self.tree.changes.deleted(id);
        self.sessions.retain(|row| row.id != id);
        self.tree.revision += 1;
        self.rebuild_tree();
        self.controls
            .selections
            .retain(|(_, conversation), _| conversation != &Some(id));
        self.controls
            .awaiting
            .retain(|(_, conversation), _| conversation != &Some(id));
        self.drafts.remove(&id);
        self.tabs.forget_position(Some(id));
        self.retain_attachment_payloads(cx);
        cx.notify();
    }

    pub(crate) fn retain_attachment_payloads(&mut self, cx: &App) {
        let current = self.draft.read(cx).content();
        let bot_drafts: Vec<_> = self.bots.inputs.values().map(|input| input.read(cx).content()).collect();
        let ids: std::collections::HashSet<_> = self
            .drafts
            .values()
            .chain(self.tabs.draft.iter().map(|tab| &tab.input))
            .chain(self.delivery.drafts())
            .chain(self.tabs.failures.values().chain(std::iter::once(&self.failure))
                .filter_map(|failure| failure.last_prompt.as_ref().map(|draft| &draft.content)))
            .chain(bot_drafts.iter())
            .chain(std::iter::once(&current))
            .flat_map(|content| content.tokens())
            .filter_map(|span| crate::attachment::Attachment::read(span.token()))
            .map(|file| file.id)
            .collect();
        self.attachments.retain(|id, _| ids.contains(id));
    }

    pub fn clear_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.file_task.take();
        self.preview.take();
        self.reply_artifacts=Default::default();
        self.composer_activity.update(cx,|s,cx|s.reset(cx));
        self.preparation = None;
        self.page_request.take();
        self.controls.error = None;
        self.controls.saving = None;
        self.controls.requested_model = None;
        self.controls.failed_model = None;
        self.controls.queued_model = None;
        self.page_view.take();
        let id = self.tab_id();
        self.failure.retry.timer.take();
        self.failure.diagnostics.cancel();
        if let Some(id) = id.filter(|id| self.tabs.order.contains(&Some(*id))) {
            self.remember_latest(cx);
            self.tabs.completions.insert(id, std::mem::take(&mut self.history.completions));
        }
        if self.tabs.order.contains(&id) && self.failure.last_prompt.is_some() {
            self.tabs
                .failures
                .insert(id, std::mem::take(&mut self.failure));
        }
        self.stash_draft_tab(cx);
        if let Some(old) = self.selected.take() {
            self.delivery.pause_staged(old.id);
            if self.tabs.order.contains(&Some(old.id)) {
                self.drafts.insert(old.id, self.draft.read(cx).content());
            }
        }
        self.epoch += 1;
        self.uploading = false;
        self.watch.take();
        self.connection = None;
        self.fork_available = false;
        self.fork_pending = false;
        self.snapshot_after = None;
        self.session_usage = Default::default();
        self.tasks.background = 0;
        self.delivery.reset();
        self.side.reset(cx);
        self.conversation_share.take();
        self.cards = Default::default();
        self.failure = Default::default();
        self.status.clear();
        self.streaming = false;
        self.draw_activity_border = false;
        self.before = 0;
        self.reading_history = false;
        self.older_pending = false;
        self.set_draft_content("", window, cx);
        self.history.clear();
        self.tail.clear();
        self.retain_attachment_payloads(cx);
        self.show_web_layers(self.dialog_count == 0, cx);
    }

    pub fn select_project(
        &mut self,
        project: Project,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.busy {
            return;
        }
        if !self.register_tab(None, cx) {
            return;
        }
        self.close_sidebar_drawer(window, cx);
        let agent = project.default_agent_type.as_ref()
            .filter(|key| self.agents.iter().any(|a| a.enabled && &a.agent_type == *key))
            .cloned().unwrap_or_else(|| self.selector_scope().0);
        self.restore_draft_in(Some((Some(project), agent)), window, cx);
        self.rebuild_tree();
        #[cfg(windows)]
        crate::tray::refresh_recent(cx);
        cx.notify();
    }

    pub(crate) fn select(
        &mut self,
        (folder, item): (Project, Conversation),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.busy {
            return;
        }
        // 先取出即将显示的末页，避免把切出的会话放入缓存时恰好淘汰它。
        let latest = self.tabs.recent.take(&item);
        self.clear_selection(window, cx);
        self.project = Some(folder);
        let draft = self.drafts.remove(&item.id).unwrap_or_else(|| "".into());
        self.restore_tab_input((Some(item.id), draft), window, cx);
        self.home.independent = item.kind == "chat";
        self.failure = self
            .tabs
            .failures
            .remove(&Some(item.id))
            .unwrap_or_default();
        self.selected = Some(item.clone());
        self.restore_staged(cx);
        self.history.completions = self.tabs.completions.remove(&item.id).unwrap_or_default();
        self.load_models(false, cx);
        self.open_latest(latest, cx);
        self.observe_existing(item, cx);
        cx.notify();
    }
}

#[path = "workspace_catalog.rs"]
mod catalog_view;
pub(crate) use catalog_view::SidebarChanges;

#[path = "workspace_history.rs"]
mod history_view;
