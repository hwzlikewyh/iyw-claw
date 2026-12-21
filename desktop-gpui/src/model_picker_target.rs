use super::*;
use crate::selector_data::Selection;
pub(crate) fn view(
    target: (WeakEntity<Workspace>, Scope),
    popup: WeakEntity<PopoverState>,
    w: &mut Window,
    cx: &mut App,
) -> Entity<ModelPicker> {
    member_view((target.0, target.1, None), popup, w, cx)
}
pub(crate) type Member = (i32, i32);
pub(crate) fn member_view(
    target: (WeakEntity<Workspace>, Scope, Option<Member>),
    popup: WeakEntity<PopoverState>,
    w: &mut Window,
    cx: &mut App,
) -> Entity<ModelPicker> {
    let key = format!("models:{}:{:?}:{:?}", target.1 .0, target.1 .1, target.2);
    let panel = w.use_keyed_state(SharedString::from(key), cx, |w, cx| {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder("搜索模型…"));
        cx.subscribe(&query, |s: &mut ModelPicker, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.active = None;
                s.preview = None;
                s.behavior = None;
                s.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        })
        .detach();
        query.update(cx, |q, cx| q.focus(w, cx));
        let active = target.0.upgrade().and_then(|owner| {
            owner.read(cx).picker_selection(target.2, &target.1).values.get("model").cloned()
        });
        ModelPicker {
            main_bounds: Default::default(),
            detail_bounds: Default::default(),
            hover_top: None,
            owner: target.0,
            scope: target.1,
            member: target.2,
            popup: popup.clone(),
            query,
            active,
            scroll: UniformListScrollHandle::new(),
            revision: String::new(),
            preview: None,
            behavior: None,
        }
    });
    let revision = panel
        .read(cx)
        .owner
        .upgrade()
        .map(|owner| {
            let s = owner.read(cx);
            let picker = panel.read(cx);
            let catalog = s.controls.catalogs.get(&picker.scope.0);
            format!(
                "{}:{:?}:{:?}",
                s.controls.epoch,
                catalog.map(|c| (c.revision, c.loading)),
                picker.selection(s).values
            )
        })
        .unwrap_or_default();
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
    pub(super) fn selection(&self, s: &Workspace) -> Selection {
        s.picker_selection(self.member, &self.scope)
    }
    pub(super) fn commit(
        &self,
        (model, option): (String, Option<(String, String)>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (owner, scope, popup) = (self.owner.clone(), self.scope.clone(), self.popup.clone());
        let member = self.member;
        w.defer(cx, move |w, cx| {
            let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
            let _ = owner.update(cx, |s, cx| {
                if let Some(member) = member {
                    s.set_bot_model((member, scope.0), (model, option), cx);
                } else if s.selector_scope() == scope {
                    if let Some(option) = option {
                        s.set_model_behavior(model, option, cx);
                    } else {
                        s.set_selector("model".into(), model, cx);
                    }
                }
            });
        });
    }
}
