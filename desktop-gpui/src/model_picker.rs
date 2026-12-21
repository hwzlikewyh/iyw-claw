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
    member: Option<Member>,
    popup: WeakEntity<PopoverState>,
    query: Entity<InputState>,
    active: Option<String>,
    scroll: UniformListScrollHandle,
    revision: String,
    preview: Option<String>,
    behavior: Option<String>,
}
#[path = "model_picker_target.rs"]
mod target;
pub(crate) use target::{view, member_view, Member};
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
            self.selection(o.read(cx)).values.get("model") == Some(&model.id)
        });
        let switching=self.owner.upgrade().is_some_and(|o|o.read(cx).controls.saving.is_some());
        if current && !switching && !self.model_settings(model, cx).is_empty() {
            self.preview = Some(model.id.clone());
            cx.notify();
        } else {
            self.commit((model.id.clone(),None), w,cx);
        }
    }
    fn row(
        &self,
        model: &Model,
        (index, active, compact): (usize, bool, bool),
        cx: &Context<Self>,
    ) -> impl IntoElement {
        use gpui_kit::base::ElementExt;
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
        let measure = bounds.clone();
        let c = Colors::get(cx);
        let selected = self.owner.upgrade().is_some_and(|o| {
            self.selection(o.read(cx)).values.get("model") == Some(&model.id)
        });
        let picked = std::rc::Rc::new(model.clone());
        let hovered = picked.clone();
        let hint = model.name.clone();
        Button::new(("model-row", index))
            .on_prepaint(move |b, _, _| measure.set(b))
            .role(Role::ListBoxOption)
            .selected(selected)
            .accessibility_label(model.name.clone())
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .flex().w_full().min_w_0()
            .h(rems(row_height(compact)))
            .px_2().gap_2().rounded(px(10.)).items_center().text_sm()
            .when(active, |b| b.bg(c.muted))
            .when(selected, |b| b.bg(c.primary.opacity(0.1)))
            .focus_visible(move |v| v.bg(c.primary.opacity(0.14)))
            .child(self.model_icon(model, cx))
            .child(model_label(model, (index, selected, compact), c))
            .child(h_flex().w(rems(0.875)).flex_shrink_0().when(selected, |d| {
                d.child(gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Check)
                    .size(rems(0.875)).text_color(c.primary_text()))
            }))
            .on_hover(cx.listener(move |s, over, _, cx| {
                if *over {
                    s.hover_top = Some(bounds.get().top());
                    s.show_model(&hovered, cx);
                }
            }))
            .on_click(cx.listener(move |s, _, w, cx| s.select(&picked, w, cx)))
    }

    fn model_icon(&self, model: &Model, cx: &App) -> AnyElement {
        let image = model.icon.as_ref().and_then(|url| {
            self.owner.upgrade().and_then(|o| o.read(cx).controls.icons.get(url).and_then(Clone::clone))
        });
        if let Some(image) = image {
            return img(image).size_4().flex_shrink_0().into_any_element();
        }
        gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Box)
            .size_4().flex_shrink_0().text_color(Colors::get(cx).muted_fg).into_any_element()
    }
}

fn row_height(compact: bool) -> f32 {
    if compact { 3.125 } else { 2. }
}

fn model_label(model: &Model, (index, selected, compact): (usize, bool, bool), c: Colors) -> Div {
    let title = div().min_w_0().truncate().line_height(rems(1.25))
        .when(!compact, |v| v.flex_1())
        .when(compact, |v| v.w_full())
        .when(selected, |v| v.font_weight(FontWeight::SEMIBOLD))
        .child(model.name.clone());
    let multiplier = model.multiplier.filter(|n| n.is_finite() && *n >= 0.);
    let meta = h_flex().flex_shrink_0().gap_1p5()
        .when(!model.efforts.is_empty(), |v| v.child(
            div().rounded_full().px(px(6.)).text_size(px(10.)).line_height(px(16.))
                .text_color(c.primary_text()).bg(c.primary.opacity(0.1))
                .whitespace_nowrap().child("支持思考"),
        ))
        .when_some(multiplier, |v, n| {
            let price = crate::model_picker_format::multiplier(n);
            v.child(div().id(("model-price", index)).role(Role::Label)
                .aria_label(price.clone()).whitespace_nowrap()
                .text_size(px(11.)).line_height(px(16.)).text_color(c.muted_fg).child(price))
        });
    let content = if compact { v_flex().items_start().gap(px(3.)) } else { h_flex().gap_2() };
    content.min_w_0().flex_1().child(title)
        .when(!model.efforts.is_empty() || multiplier.is_some(), |v| v.child(meta))
}
#[path = "model_picker_behavior.rs"]
mod behavior;
#[path = "model_picker_groups.rs"]
mod groups;

#[path = "model_picker_view.rs"]
mod view;
