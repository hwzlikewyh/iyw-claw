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
    main_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    detail_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    hover_top: Option<Pixels>,
    owner: WeakEntity<Workspace>,
    scope: Scope,
    popup: WeakEntity<PopoverState>,
    query: Entity<InputState>,
    active: Option<String>,
    scroll: UniformListScrollHandle,
    revision: String,
    preview: Option<String>,
    behavior: Option<String>,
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
            owner.read(cx).selector_selection().values.get("model").cloned()
        });
        ModelPicker {
            main_bounds:Default::default(),
            detail_bounds:Default::default(),
            hover_top:None,
            owner: target.0,
            scope: target.1,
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
    fn rows(&self, cx: &App) -> Vec<groups::Row> {
        let Some(owner) = self.owner.upgrade() else {
            return Vec::new();
        };
        let Some(catalog) = owner.read(cx).controls.catalogs.get(&self.scope.0) else {
            return Vec::new();
        };
        groups::rows(&catalog.models, &self.query.read(cx).value())
    }
    fn preview_model(&self, cx: &App) -> Option<Model> {
        self.owner.upgrade().and_then(|o| {
            o.read(cx)
                .controls
                .catalogs
                .get(&self.scope.0)
                .and_then(|c| {
                    c.models
                        .iter()
                        .find(|m| Some(&m.id) == self.preview.as_ref())
                        .cloned()
                })
        })
    }
    fn active_row(&self, rows: &[groups::Row]) -> Option<usize> {
        rows.iter().position(|r| matches!(r, groups::Row::Model(m) if self.active.as_ref() == Some(&m.id)))
            .or_else(|| rows.iter().position(|r| matches!(r, groups::Row::Model(_))))
    }
    fn show_model(&mut self, model: &Model, cx: &mut Context<Self>) {
        if self.active.as_ref() == Some(&model.id) && self.preview.as_ref() == Some(&model.id) {
            return;
        }
        self.active = Some(model.id.clone());
        if self.preview.as_deref() != Some(&model.id) {
            self.preview = Some(model.id.clone());
            self.behavior = None;
        }
        cx.notify();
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
        if self
            .query
            .update(cx, |q, cx| q.marked_text_range(w, cx).is_some())
        {
            return;
        }
        let rows = self.rows(cx);
        let indices: Vec<_> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| matches!(r, groups::Row::Model(_)).then_some(i))
            .collect();
        if indices.is_empty() {
            return;
        }
        let position = self.active_row(&rows).and_then(|row| indices.binary_search(&row).ok()).unwrap_or(0);
        let next = match event.keystroke.key.as_str() {
            "down" => indices[(position + 1).min(indices.len() - 1)],
            "up" => indices[position.saturating_sub(1)],
            "home" => indices[0],
            "end" => *indices.last().unwrap(),
            "enter" => {
                if let groups::Row::Model(model) = &rows[indices[position]] {
                    self.select(model, w, cx);
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        if let groups::Row::Model(model) = &rows[next] {
            self.show_model(model, cx);
        }
        self.scroll.scroll_to_item(next, ScrollStrategy::Center);
        cx.stop_propagation();
    }
    fn select(&mut self, model: &Model, w: &mut Window, cx: &mut Context<Self>) {
        let current = self.owner.upgrade().is_some_and(|o| {
            o.read(cx).selector_selection().values.get("model") == Some(&model.id)
        });
        let switching=self.owner.upgrade().is_some_and(|o|o.read(cx).controls.saving.is_some());
        if current && !switching && !self.model_settings(model, cx).is_empty() {
            self.preview = Some(model.id.clone());
            cx.notify();
        } else {
            self.choose(model.id.clone(), w, cx);
        }
    }
    fn row(&self, model: &Model, (index, active): (usize, bool), cx: &Context<Self>) -> impl IntoElement {
        use gpui_kit::base::ElementExt;
        let bounds=std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let measure=bounds.clone();
        let c = Colors::get(cx);
        let selected = self.owner.upgrade().is_some_and(|o| {
            o.read(cx).selector_selection().values.get("model") == Some(&model.id)
        });
        let picked = model.clone();
        let hovered = model.clone();
        Button::new(("model-row", index))
            .on_prepaint(move|b,_,_|measure.set(b))
            .accessibility_label(model.name.clone())
            .flex()
            .w_full()
            .min_h(px(32.))
            .h(rems(2.))
            .px_2()
            .gap_2()
            .rounded(px(10.))
            .items_center()
            .text_sm()
            .when(active, |b| b.bg(c.muted))
            .when(selected, |b| b.bg(c.primary.opacity(0.1)))
            .child(
                model
                    .icon
                    .as_ref()
                    .and_then(|url| {
                        self.owner
                            .upgrade()
                            .and_then(|o| o.read(cx).controls.icons.get(url).and_then(Clone::clone))
                    })
                    .map(|image| img(image).size(px(16.)).flex_shrink_0().into_any_element())
                    .unwrap_or_else(|| {
                        gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Box)
                            .size(px(16.))
                            .text_color(c.muted_fg)
                            .into_any_element()
                    }),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .when(selected, |s| s.font_weight(FontWeight::SEMIBOLD))
                    .child(model.name.clone()),
            )
            .when(!model.efforts.is_empty(), |b| {
                b.child(
                    div()
                        .rounded_full()
                        .px(px(6.))
                        .text_size(px(10.))
                        .line_height(rems(0.9375))
                        .text_color(c.primary_text())
                        .bg(c.primary.opacity(0.1))
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .child("支持思考"),
                )
            })
            .when_some(model.multiplier, |b, n| {
                let label = crate::model_picker_format::multiplier(n);
                b.child(
                    div()
                        .id(("model-price", index))
                        .role(Role::Label)
                        .aria_label(label.clone())
                        .flex_shrink_0()
                        .w(rems(3.))
                        .whitespace_nowrap()
                        .flex().justify_end()
                        .text_size(rems(0.6875))
                        .text_color(c.muted_fg)
                        .child(label),
                )
            })
            .child(h_flex().w(rems(0.875)).flex_shrink_0().when(selected, |d| {
                d.child(
                    gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Check)
                        .size(rems(0.875))
                        .text_color(c.primary),
                )
            }))
            .on_hover(cx.listener(move |s, over, _, cx| {
                if *over {
                    s.hover_top=Some(bounds.get().top());
                    s.show_model(&hovered, cx);
                }
            }))
            .on_click(cx.listener(move |s, _, w, cx| s.select(&picked, w, cx)))
    }
}
#[path = "model_picker_behavior.rs"]
mod behavior;
#[path = "model_picker_groups.rs"]
mod groups;

#[path = "model_picker_view.rs"]
mod view;
