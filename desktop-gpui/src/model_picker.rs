use crate::{
    appearance::Colors, selector_data::Model, selector_state::Scope, workspace::Workspace,
};
use gpui_kit::{
    base::Button,
    component::{
        h_flex,
        input::{Input, InputEvent, InputState},
        popover::PopoverState,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};

pub(crate) struct ModelPicker {
    owner: WeakEntity<Workspace>,
    scope: Scope,
    popup: WeakEntity<PopoverState>,
    query: Entity<InputState>,
    active: usize,
    scroll: UniformListScrollHandle,
    revision: String,
}
pub(crate) fn view(
    target: (WeakEntity<Workspace>, Scope),
    popup: WeakEntity<PopoverState>,
    w: &mut Window,
    cx: &mut App,
) -> Entity<ModelPicker> {
    let key = format!("models:{}:{:?}", target.1 .0, target.1 .1);
    let panel = w.use_keyed_state(SharedString::from(key), cx, |w, cx| {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder("搜索模型…"));
        cx.subscribe(&query, |s: &mut ModelPicker, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.active = 0;
                s.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
        })
        .detach();
        query.update(cx, |q, cx| q.focus(w, cx));
        ModelPicker {
            owner: target.0,
            scope: target.1,
            popup: popup.clone(),
            query,
            active: 0,
            scroll: UniformListScrollHandle::new(),
            revision: String::new(),
        }
    });
    let revision = panel
        .read(cx)
        .owner
        .upgrade()
        .map(|owner| {
            let s = owner.read(cx);
            let catalog = s.controls.catalogs.get(&s.selector_scope().0);
            format!(
                "{}:{:?}:{:?}",
                s.controls.epoch,
                catalog.map(|c| (c.revision, c.loading)),
                s.selector_selection().values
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
    fn models(&self, cx: &App) -> Vec<Model> {
        let Some(owner) = self.owner.upgrade() else {
            return Vec::new();
        };
        let query = self.query.read(cx).value().to_lowercase();
        owner
            .read(cx)
            .controls
            .catalogs
            .get(&self.scope.0)
            .map(|c| {
                c.models
                    .iter()
                    .filter(|m| {
                        query.split_whitespace().all(|q| {
                            format!("{} {} {}", m.name, m.id, m.description)
                                .to_lowercase()
                                .contains(q)
                        })
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
    fn choose(&self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        let (owner, scope, popup) = (self.owner.clone(), self.scope.clone(), self.popup.clone());
        w.defer(cx, move |w, cx| {
            let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
            let _ = owner.update(cx, |s, cx| {
                if s.selector_scope() == scope {
                    s.set_selector("model".into(), id, cx);
                }
            });
        });
    }
    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let models = self.models(cx);
        if models.is_empty() {
            return;
        }
        match event.keystroke.key.as_str() {
            "down" => self.active = (self.active + 1).min(models.len() - 1),
            "up" => self.active = self.active.saturating_sub(1),
            "enter" => {
                self.choose(models[self.active.min(models.len() - 1)].id.clone(), w, cx);
            }
            _ => return,
        }
        self.scroll.scroll_to_item(self.active, ScrollStrategy::Top);
        cx.stop_propagation();
        cx.notify();
    }
    fn row(&self, model: &Model, index: usize, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let selected = self.owner.upgrade().is_some_and(|o| {
            o.read(cx).selector_selection().values.get("model") == Some(&model.id)
        });
        let id = model.id.clone();
        Button::new(("model-row", index))
            .accessibility_label(model.name.clone())
            .flex()
            .w_full()
            .h(px(32.))
            .px_2()
            .gap_2()
            .rounded(px(10.))
            .items_center()
            .text_size(px(14.))
            .when(self.active == index, |b| b.bg(c.muted))
            .when(selected, |b| {
                b.bg(c.primary.opacity(0.1))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .when_some(
                model.icon.as_ref().and_then(|url| {
                    self.owner
                        .upgrade()
                        .and_then(|o| o.read(cx).controls.icons.get(url).and_then(Clone::clone))
                }),
                |b, image| b.child(img(image).size(px(16.))),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .child(model.name.clone()),
            )
            .when(!model.efforts.is_empty(), |b| {
                b.child(
                    div()
                        .rounded_full()
                        .px(px(6.))
                        .text_size(px(10.))
                        .text_color(c.primary)
                        .bg(c.primary.opacity(0.1))
                        .child("思考"),
                )
            })
            .child(
                div().w(px(48.)).text_right().text_size(px(11.)).child(
                    model
                        .multiplier
                        .map(|n| format!("{n}×"))
                        .unwrap_or_else(|| "—".into()),
                ),
            )
            .child(
                div()
                    .w(px(14.))
                    .text_color(c.primary)
                    .child(if selected { "✓" } else { "" }),
            )
            .on_hover(cx.listener(move |s, over, _, cx| {
                if *over && s.active != index {
                    s.active = index;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |s, _, w, cx| s.choose(id.clone(), w, cx)))
    }
}
#[path = "model_picker_view.rs"]
mod view;
