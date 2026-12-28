use super::*;
use crate::selector_data::Selection;
use gpui_kit::component::{notification::Notification, WindowExt};
use routes::{Choice, Group};
pub(crate) fn view(
    target: (WeakEntity<Workspace>, Scope),
    popup: WeakEntity<PopoverState>,
    w: &mut Window,
    cx: &mut App,
) -> Entity<ModelPicker> {
    member_view((target.0, target.1, None), popup, w, cx)
}
pub(crate) type Member = (i32, i32);
type Target = (WeakEntity<Workspace>, Scope, Option<Member>);

#[derive(Default, PartialEq)]
pub(super) struct Revision {
    pub(super) account: u64,
    routes: u64,
    catalog: Option<(u64, bool)>,
    pub(super) saving: bool,
    pub(super) failed: bool,
    pub(super) values: std::collections::BTreeMap<String, String>,
}

impl ModelPicker {
    fn revision(&self, cx: &App) -> Revision {
        let Some(owner) = self.owner.upgrade() else { return Revision::default() };
        let state = owner.read(cx);
        let controls = &state.controls;
        Revision {
            account: controls.epoch,
            routes: controls.routes.revision,
            catalog: controls.catalogs.get(&self.scope.0).map(|c| (c.revision, c.loading)),
            saving: controls.saving.is_some(),
            failed: self.member.is_none() && controls.failed_model.is_some(),
            values: self.selection(state).values,
        }
    }
}

pub(crate) fn member_view(
    target: Target,
    popup: WeakEntity<PopoverState>,
    w: &mut Window,
    cx: &mut App,
) -> Entity<ModelPicker> {
    let key = format!("models:{}:{:?}:{:?}", target.1 .0, target.1 .1, target.2);
    let panel = w.use_keyed_state(SharedString::from(key), cx, |w, cx| ModelPicker::new((target, popup.clone()), w, cx));
    let revision = panel.read(cx).revision(cx);
    if panel.read(cx).revision != revision {
        panel.update(cx, |p, cx| {
            p.revision = revision;
            cx.notify();
        });
    }
    if panel.read(cx).popup.entity_id() != popup.entity_id() {
        panel.update(cx, |p, _| p.popup = popup);
    }
    panel
}

impl ModelPicker {
    fn new((target, popup): (Target, WeakEntity<PopoverState>), w: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder("搜索模型…"));
        cx.subscribe(&query, |s: &mut ModelPicker, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.active = None;
                s.preview = None;
                s.list_revision = None;
                s.hover_top = None;
                s.behavior = None;
                s.scroll.scroll_to_item(0, ScrollStrategy::Top);
                s.stack_scroll.scroll_to_top_of_item(0);
                cx.notify();
            }
        })
        .detach();
        query.update(cx, |q, cx| q.focus(w, cx));
        let active = target.0.upgrade().and_then(|owner| {
            owner.read(cx).picker_selection(target.2, &target.1).values.get("model").cloned().map(Key::Model)
        });
        ModelPicker {
            main_bounds: Default::default(),
            detail_bounds: Default::default(),
            hover_top: None,
            owner: target.0,
            scope: target.1,
            member: target.2,
            popup,
            query,
            active,
            list_revision: None,
            items: Default::default(),
            scroll: UniformListScrollHandle::new(),
            stack_scroll: ScrollHandle::new(),
            revision: Revision::default(),
            preview: None,
            behavior: None,
        }
    }
}

impl ModelPicker {
    pub(super) fn selection(&self, s: &Workspace) -> Selection {
        s.picker_selection(self.member, &self.scope)
    }

    pub(super) fn select_group(&mut self, group: &Group, w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else { return };
        let workspace = owner.read(cx);
        let controls = &workspace.controls;
        if controls.routes.saving || controls.saving.is_some() { return; }
        let Some(catalog) = controls.catalogs.get(&self.scope.0) else { return };
        let Some(group) = catalog.routes.group(&group.id) else { return };
        let failed = controls.failed_model.as_ref().filter(|_| self.member.is_none());
        let current = self.selection(workspace).values.remove("model");
        let covered = current.as_ref().is_some_and(|id| group.models.contains(id));
        let selected = controls.routes.choice.group.as_ref() == Some(&group.id);
        // 路由可能先保存成功，随后运行时拒绝切换。再次选中该组时只重试模型。
        let retry = failed.filter(|id| !covered && group.models.contains(id));
        let clear = selected && retry.is_none();
        let target = match (clear, covered) {
            (true, _) => None,
            (_, true) => current.filter(|_| failed.is_some()),
            _ => group.models.iter().find(|id| catalog.models.iter().any(|m| &m.id == *id)).cloned(),
        };
        let choice = Choice { group: (!clear).then(|| group.id.clone()), channel: None };
        self.show(Key::Group(group.id.clone()), None, cx);
        match target {
            Some(model) => self.apply_change(Change { model, option: None, group: choice.group }, w, cx),
            None => self.choose_route(choice, w, cx),
        }
    }

    pub(super) fn commit(
        &self,
        (model, option): (String, Option<(String, String)>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_change(Change { model, option, group: None }, w, cx);
    }

    fn apply_change(&self, change: Change, w: &mut Window, cx: &mut Context<Self>) {
        let (owner, scope, popup) = (self.owner.clone(), self.scope.clone(), self.popup.clone());
        let member = self.member;
        let account = self.revision.account;
        w.defer(cx, move |w, cx| {
            let Some(owner) = owner.upgrade() else { return };
            let state = owner.read(cx);
            if state.controls.epoch != account || state.controls.routes.saving || !state.picker_active(member, &scope) {
                return;
            }
            if state.pending || state.busy || state.delivery.dispatching(state.tab_id()) { return; }
            let workspace = state.epoch;
            let changed = state.picker_selection(member, &scope).values.get("model") != Some(&change.model);
            let retry = member.is_none() && state.controls.failed_model.is_some();
            let clear = state.controls.routes.requires_clear(changed || retry);
            let route = change.group.as_ref().map(|id| Choice { group: Some(id.clone()), channel: None })
                .or_else(|| clear.then(Choice::default));
            let notice = change.notice(state, &scope, changed);
            let window = w.window_handle();
            if change.group.is_none() {
                let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
            }
            owner.update(cx, |s, cx| {
                let apply = move |s: &mut Workspace, cx: &mut Context<Workspace>| {
                    if workspace != s.epoch || !s.picker_active(member, &scope) { return; }
                    if let Some(text) = notice {
                        s.watch_picker_change((member, scope.clone()), (change.model.clone(), text, window), cx);
                    }
                    if let Some(member) = member {
                        s.set_bot_model((member, scope.0), (change.model, change.option), cx);
                    } else {
                        match change.option {
                            Some(option) => s.set_model_behavior(change.model, option, cx),
                            None => s.set_selector("model".into(), change.model, cx),
                        }
                    }
                };
                if let Some(route) = route {
                    s.save_route(route, cx, apply);
                } else {
                    apply(s, cx);
                }
            });
        });
    }
}

struct Change {
    model: String,
    option: Option<(String, String)>,
    group: Option<String>,
}

impl Change {
    fn notice(&self, state: &Workspace, scope: &Scope, changed: bool) -> Option<String> {
        if !changed { return None; }
        if self.group.is_some() {
            let models = &state.controls.catalogs.get(&scope.0)?.models;
            let model = models.iter().find(|m| m.id == self.model)?;
            return Some(format!("已切换到路由组内的模型「{}」", model.name));
        }
        let group = state.controls.group_name(&scope.0)?;
        Some(format!("已切换模型，退出路由组「{group}」"))
    }
}

impl Workspace {
    // 仅在当前会话确认了目标模型后提示，运行时拒绝或已切换标签时收回监听。
    fn watch_picker_change(
        &mut self,
        (member, scope): (Option<Member>, Scope),
        (model, text, window): (String, String, AnyWindowHandle),
        cx: &mut Context<Self>,
    ) {
        let epoch = self.epoch;
        self.controls.routes.notice = Some(cx.observe_self(move |s, cx| {
            if s.epoch == epoch && s.controls.saving.is_some() { return; }
            s.controls.routes.notice = None;
            if s.epoch != epoch || s.controls.failed_model.is_some() { return; }
            if !s.picker_active(member, &scope) { return; }
            if s.picker_selection(member, &scope).values.get("model") != Some(&model) { return; }
            let notice = Notification::info(text.clone());
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, w, cx| { w.push_notification(notice, cx); });
            });
        }));
    }
}
