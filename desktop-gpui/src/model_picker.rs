use crate::{
    appearance::Colors, selector_data::Model, selector_state::Scope, workspace::Workspace,
};
use groups::{Key, Row};
use std::rc::Rc;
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
    active: Option<Key>,
    list_revision: Option<(u64, u64)>,
    items: Rc<Vec<Row>>,
    scroll: UniformListScrollHandle,
    stack_scroll: ScrollHandle,
    revision: target::Revision,
    preview: Option<Key>,
    behavior: Option<String>,
}
#[path = "model_picker_empty.rs"]
mod empty;
#[path = "model_routes.rs"]
mod routes;
#[path = "model_route_state.rs"]
mod route_state;
#[path = "model_route_groups.rs"]
mod route_groups;
#[path = "model_route_channels.rs"]
mod route_channels;
pub(crate) use route_state::Routes;
pub(crate) use routes::Catalog as RouteCatalog;
#[path = "model_picker_target.rs"]
mod target;
pub(crate) use target::{view, member_view, Member};
impl ModelPicker {
    fn rows(&mut self, cx: &App) -> Rc<Vec<Row>> {
        let Some(owner) = self.owner.upgrade() else {
            return Rc::default();
        };
        let controls = &owner.read(cx).controls;
        let Some(catalog) = controls.catalogs.get(&self.scope.0) else {
            self.items = Rc::default();
            self.list_revision = None;
            return self.items.clone();
        };
        // 悬停与方向键只更新选中行，目录变化或输入搜索词时才重新分组。
        let revision = (controls.epoch, catalog.revision);
        if self.list_revision != Some(revision) {
            self.items = Rc::new(groups::rows(catalog, &self.query.read(cx).value()));
            self.list_revision = Some(revision);
        }
        self.items.clone()
    }
    fn preview_model(&self, cx: &App) -> Option<Model> {
        let Key::Model(id) = self.preview.as_ref()? else { return None };
        let owner = self.owner.upgrade()?;
        let catalog = owner.read(cx).controls.catalogs.get(&self.scope.0)?;
        catalog.models.iter().find(|model| &model.id == id).cloned()
    }
    fn active_row(&self, rows: &[Row]) -> Option<usize> {
        self.active.as_ref().and_then(|key| rows.iter().position(|r| r.matches(key)))
            .or_else(|| rows.iter().position(Row::selectable))
    }
    fn focus_search(&self, w: &mut Window, cx: &mut Context<Self>) {
        self.stack_scroll.scroll_to_top_of_item(0);
        let focus = self.query.read(cx).focus_handle(cx);
        if !focus.is_focused(w) {
            focus.focus(w, cx);
        }
    }
    fn show(&mut self, key: Key, top: Option<Pixels>, cx: &mut Context<Self>) {
        if self.preview.as_ref() == Some(&key) && self.hover_top == top {
            return;
        }
        self.hover_top = top;
        self.active = Some(key.clone());
        if self.preview.as_ref() != Some(&key) {
            self.preview = Some(key);
            self.behavior = None;
        }
        cx.notify();
    }
    fn key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.query.read(cx).is_composing() {
            cx.propagate();
            return;
        }
        cx.stop_propagation();
        let rows = self.rows(cx);
        let Some(current) = self.active_row(&rows) else { return };
        let next = match key {
            "down" => (current + 1..rows.len()).find(|&i| rows[i].selectable()),
            "up" => rows[..current].iter().rposition(Row::selectable),
            "home" => rows.iter().position(Row::selectable),
            "end" => rows.iter().rposition(Row::selectable),
            "enter" => {
                match &rows[current] {
                    Row::Group(group) => self.select_group(group, w, cx),
                    Row::Model(model) => self.select(model, w, cx),
                    Row::Header(_) => (),
                }
                return;
            }
            _ => return,
        }.unwrap_or(current);
        let key = match &rows[next] {
            Row::Group(group) => Key::Group(group.id.clone()),
            Row::Model(model) => Key::Model(model.id.clone()),
            Row::Header(_) => return,
        };
        self.stack_scroll.scroll_to_top_of_item(0);
        self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        self.show(key, None, cx);
    }
    fn select(&mut self, model: &Model, w: &mut Window, cx: &mut Context<Self>) {
        let current = self.revision.values.get("model") == Some(&model.id);
        let switching = self.revision.saving || self.revision.failed;
        if current && !switching && (self.channel_info(model, cx).is_some() || !self.model_settings(model, cx).is_empty()) {
            self.show(Key::Model(model.id.clone()), self.hover_top, cx);
            self.stack_scroll.scroll_to_top_of_item(1);
            cx.notify();
        } else {
            self.commit((model.id.clone(), None), w, cx);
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
        let selected = self.revision.values.get("model") == Some(&model.id);
        let items = self.items.clone();
        let hovered = model.id.clone();
        let hint = model.name.clone();
        Button::new(("model-row", index))
            .on_prepaint(move |b, _, _| measure.set(b))
            .role(Role::ListBoxOption)
            .tab_stop(false)
            .selected(selected)
            .accessibility_label(model.name.clone())
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .flex().w_full().min_w_0()
            .h(rems(row_height(compact)))
            .px_2().gap_2().rounded(px(8.)).items_center().text_sm()
            .when(active, |b| b.bg(c.muted))
            .when(selected, |b| b.bg(c.primary.opacity(0.1)))
            .focus_visible(move |v| v.bg(c.primary.opacity(0.14)))
            .child(self.model_icon(model, cx))
            .child(model_label((model, self.price(model, false, cx)), (index, selected, compact), c))
            .child(check_mark(selected, c))
            .on_hover(cx.listener(move |s, over, w, cx| {
                if *over && !w.last_input_was_keyboard() {
                    s.show(Key::Model(hovered.clone()), Some(bounds.get().top()), cx);
                }
            }))
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .on_click(cx.listener(move |s, _, w, cx| {
                if !Rc::ptr_eq(&items, &s.items) { return; }
                if let Row::Model(model) = &items[index] { s.select(model, w, cx); }
            }))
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

fn check_mark(selected: bool, c: Colors) -> Div {
    h_flex().w(rems(0.875)).flex_shrink_0().when(selected, |d| {
        d.child(gpui_kit::component::Icon::from(gpui_kit::assets::IconName::Check)
            .size(rems(0.875)).text_color(c.primary_text()))
    })
}

fn amber(c: Colors) -> Hsla {
    rgb(if c.dark { 0xfbbf24 } else { 0x92400e }).into()
}

fn price_label(value: f64, selected: bool, c: Colors) -> Div {
    div().whitespace_nowrap().text_size(px(11.)).line_height(px(16.)).text_color(c.muted_fg)
        .when(selected, |v| v.text_color(amber(c)).font_weight(FontWeight::SEMIBOLD))
        .child(crate::model_picker_format::multiplier(value))
}

fn model_label((model, price): (&Model, Option<f64>), (index, selected, compact): (usize, bool, bool), c: Colors) -> Div {
    let title = div().min_w_0().truncate().line_height(rems(1.25))
        .when(!compact, |v| v.flex_1())
        .when(compact, |v| v.w_full())
        .when(selected, |v| v.font_weight(FontWeight::SEMIBOLD))
        .child(model.name.clone());
    let multiplier = price.filter(|n| n.is_finite() && *n >= 0.);
    let meta = h_flex().flex_shrink_0().gap_1p5()
        .when(!model.efforts.is_empty(), |v| v.child(
            div().rounded_full().px(px(6.)).text_size(px(10.)).line_height(px(16.))
                .text_color(c.primary_text()).bg(c.primary.opacity(0.1))
                .whitespace_nowrap().child("支持思考"),
        ))
        .when_some(multiplier, |v, n| {
            let price = crate::model_picker_format::multiplier(n);
            v.child(h_flex().id(("model-price", index)).role(Role::Label)
                .w(rems(5.)).justify_end().aria_label(price).child(price_label(n, selected, c)))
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
