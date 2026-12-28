use crate::{service::Service, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    base::{Button, Popover, PopoverState},
    component::{
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex, ActiveTheme, Icon,
    },
    prelude::FluentBuilder,
    *,
};
use serde_json::{json, Value};
use std::{cell::Cell, rc::Rc};

#[path = "composer_menu_connectors.rs"]
mod connectors;
#[path = "composer_menu_icons.rs"]
mod icons;
#[path = "composer_menu_items.rs"]
mod items;
#[path = "composer_menu_keys.rs"]
mod keys;
#[path = "composer_menu_render.rs"]
mod view;
use crate::composer_source_menu::{Choice, Kind, Scope};
use items::{Action, Item, Section};

struct Menu {
    scope: Scope,
    owner: WeakEntity<Workspace>,
    api: Option<Service>,
    popup: Option<WeakEntity<PopoverState>>,
    focus: FocusHandle,
    query: Entity<InputState>,
    selected: Section,
    branch: Option<Section>,
    cursor: Option<usize>,
    scroll: ScrollHandle,
    parent_bounds: Rc<Cell<Bounds<Pixels>>>,
    child_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    skills: Items,
    plugins: Items,
    quick: Items,
    connectors: Items,
    connector_data: Value,
    icons: icons::MenuIcons,
    confirmation: Option<String>,
    saving: bool,
    hover_generation: u64,
    previous_pointer: Option<Point<Pixels>>,
    keyboard: bool,
}
#[derive(Default)]
struct Items {
    rows: Option<Vec<Item>>,
    loading: bool,
    error: Option<String>,
}

impl Workspace {
    pub(super) fn quick_message_menu(&self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let scope = Scope::of(self);
        let key: SharedString = format!(
            "composer-menu:{}:{}:{:?}:{:?}:{}",
            self.epoch, scope.agent, scope.path, scope.conversation, self.controls.epoch
        )
        .into();
        let api = self.api.clone();
        let disabled = self.pending || self.busy || self.uploading;
        let menu = w.use_keyed_state(key.clone(), cx, move |w, cx| Menu::new((scope, owner, api), w, cx));
        if self.shown_task(cx).is_some() && menu.read(cx).needs_task_skills() {
            menu.update(cx, |menu, cx| menu.load(Section::Skill, cx));
        }
        let focus = menu.read(cx).focus.clone();
        let state = menu.clone();
        let muted = cx.theme().muted;
        let trigger = Button::new("composer-tools")
            .size(rems(1.5))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .accessibility_label("添加")
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new("添加附件或引用").build(w, cx))
            .text_color(cx.theme().muted_foreground)
            .hover(move |b| b.bg(muted))
            .child(crate::sidebar_controls::icon(include_bytes!("../assets/settings/Plus.svg"), 16.));
        if disabled {
            return trigger.disabled(true).into_any_element();
        }
        Popover::new((ElementId::from(key), "surface"))
            .anchor(Anchor::BottomLeft)
            .offset(px(4.))
            .track_focus(&focus)
            .overlay_closable(false)
            .trigger(trigger)
            .on_open_change(move |open, w, cx| {
                state.update(cx, |s, cx| s.open_changed(*open, w, cx));
            })
            .content(move |_, _, cx| {
                let popup = cx.weak_entity();
                menu.update(cx, |s, _| s.popup = Some(popup));
                menu
            })
            .into_any_element()
    }
}

impl Menu {
    fn open_changed(&mut self, open: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.branch = None;
        self.cursor = None;
        self.confirmation = None;
        self.child_bounds.set(None);
        self.selected = Section::File;
        self.keyboard = w.last_input_was_keyboard();
        if open {
            self.load(Section::Quick, cx);
            if self.needs_task_skills() {
                self.load(Section::Skill, cx);
            }
        } else {
            self.hover_generation += 1;
        }
        w.refresh();
    }

    fn new(
        (scope, owner, api): (Scope, WeakEntity<Workspace>, Option<Service>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx));
        cx.subscribe(&query, |s: &mut Menu, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.cursor = None;
                s.scroll.scroll_to_item(0);
                cx.notify();
            }
        })
        .detach();
        Self {
            scope,
            owner,
            api,
            popup: None,
            focus: cx.focus_handle(),
            query,
            selected: Section::File,
            branch: None,
            cursor: None,
            scroll: ScrollHandle::new(),
            parent_bounds: Default::default(),
            child_bounds: Default::default(),
            skills: Default::default(),
            plugins: Default::default(),
            quick: Default::default(),
            connectors: Default::default(),
            connector_data: Value::Null,
            icons: Default::default(),
            confirmation: None,
            saving: false,
            hover_generation: 0,
            previous_pointer: None,
            keyboard: false,
        }
    }

    fn needs_task_skills(&self) -> bool {
        !self.scope.agent.is_empty() && !self.skills.loading
            && self.skills.rows.is_none() && self.skills.error.is_none()
    }

    fn entries(&mut self, section: Section) -> &mut Items {
        match section {
            Section::Skill => &mut self.skills,
            Section::Plugin => &mut self.plugins,
            Section::Connector => &mut self.connectors,
            _ => &mut self.quick,
        }
    }
    fn load(&mut self, section: Section, cx: &mut Context<Self>) {
        if self.entries(section).loading {
            return;
        }
        let Some(api) = self.api.clone() else {
            self.entries(section).error = Some("未连接工作区".into());
            return;
        };
        let scope = self.scope.clone();
        let data = self.entries(section);
        data.loading = true;
        data.error = None;
        cx.spawn(async move |view, cx| {
            let result =
                cx.background_executor().spawn(async move { items::fetch(section, &api, &scope) }).await;
            let _ = view.update(cx, |s, cx| {
                s.entries(section).loading = false;
                match result {
                    Ok((rows, meta)) => {
                        if section == Section::Skill {
                            let ids = rows.iter().filter(|row|crate::composer_task::Mode::of(&row.key).is_some())
                                .map(|row|row.key.clone()).collect();
                            let _ = s.owner.update(cx, |work,cx|{
                                if Scope::of(work)==s.scope {
                                    work.tasks.skills(s.scope.clone(),ids);
                                    cx.notify();
                                }
                            });
                        }
                        s.entries(section).rows = Some(rows);
                        if matches!(section, Section::Skill | Section::Plugin) {
                            s.load_row_images(cx);
                        }
                        if section == Section::Connector {
                            s.connector_data = meta;
                        }
                    }
                    Err(err) => {
                        eprintln!("{}读取失败：{err}", section.label());
                        s.entries(section).error = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn open_branch(&mut self, section: Section, w: &mut Window, cx: &mut Context<Self>) {
        self.selected = section;
        let next = section.has_children().then_some(section);
        if self.branch == next {
            return;
        }
        self.branch = next;
        self.cursor = None;
        self.confirmation = None;
        self.child_bounds.set(None);
        self.scroll = ScrollHandle::new();
        self.query.update(cx, |q, cx| {
            q.set_value("", w, cx);
            q.set_placeholder(section.placeholder(), w, cx);
        });
        if matches!(section, Section::Skill | Section::Plugin | Section::Connector) {
            if matches!(section, Section::Skill | Section::Plugin) {
                self.load_icons(cx);
            }
            self.load(section, cx);
            let query = self.query.clone();
            w.defer(cx, move |w, cx| query.update(cx, |q, cx| q.focus(w, cx)));
        } else {
            w.focus(&self.focus, cx);
        }
        cx.notify();
    }
    fn dismiss(&self, w: &mut Window, cx: &mut App) {
        let popup = self.popup.clone();
        w.defer(cx, move |w, cx| {
            if let Some(p) = popup {
                let _ = p.update(cx, |s, cx| s.dismiss(w, cx));
            }
        });
    }
    fn operate(&self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.dismiss(w, cx);
        let (owner, scope) = (self.owner.clone(), self.scope.clone());
        w.defer(cx, move |w, cx| {
            let _ = owner.update(cx, |s, cx| {
                if Scope::of(s) != scope || s.pending || s.busy {
                    return;
                }
                if let Err(error) = action.apply(s, w, cx) {
                    s.status = error;
                }
                cx.notify();
            });
        });
    }
}
