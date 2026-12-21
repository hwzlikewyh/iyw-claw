use crate::composer_dropdown::{radio, secondary, Menu};
use gpui_kit::{
    base::{ElementExt, Popover, PopoverState, Selectable},
    component::{button::Button, tooltip::Tooltip, ActiveTheme, Icon},
    prelude::FluentBuilder,
    *,
};
use std::cell::Cell;
use std::rc::Rc;

const WINDOW_MARGIN: f32 = 8.;
const GAP: f32 = 0.25;
const MIN_WIDTH: f32 = 10.;
const MAX_WIDTH: f32 = 22.;
const MAX_HEIGHT: f32 = 20.;
const ROW_HEIGHT: f32 = 2.25;
const LABEL_SIZE: f32 = 0.875;
const ROW_INSET: f32 = 4.;
const ICON_SPACE: f32 = 1.625;

type Pick = Box<dyn Fn(&mut Window, &mut App)>;
pub(crate) struct OptionRow {
    name: SharedString,
    checked: bool,
    disabled: bool,
    icon: Option<Icon>,
    pick: Pick,
}

impl OptionRow {
    pub fn disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }
    pub fn icon(&mut self, icon: impl Into<Icon>) {
        self.icon = Some(icon.into());
    }
}

#[derive(Default)]
pub(crate) struct Options(Vec<OptionRow>);

impl Options {
    pub fn option(
        &mut self,
        label: impl Into<SharedString>,
        checked: bool,
        pick: impl Fn(&mut Window, &mut App) + 'static,
    ) -> &mut OptionRow {
        self.0.push(OptionRow {
            name: label.into(),
            checked,
            disabled: false,
            icon: None,
            pick: Box::new(pick),
        });
        self.0.last_mut().unwrap()
    }
}

pub(crate) trait ChoiceMenu {
    fn choices(self, label: impl Into<SharedString>, build: impl FnOnce(&mut Options) + 'static) -> Picker;
}

#[derive(IntoElement)]
pub(crate) struct Picker {
    id: ElementId,
    trigger: Button,
    label: SharedString,
    build: Box<dyn FnOnce(&mut Options)>,
}

impl ChoiceMenu for Button {
    fn choices(
        mut self,
        label: impl Into<SharedString>,
        build: impl FnOnce(&mut Options) + 'static,
    ) -> Picker {
        let id = self.interactivity().element_id.clone().unwrap_or_else(|| "options".into());
        Picker { id, trigger: self, label: label.into(), build: Box::new(build) }
    }
}

impl RenderOnce for Picker {
    fn render(mut self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = SharedString::from(format!("choice:{}", self.id));
        let state = w.use_keyed_state(SharedString::from(format!("{id}:bounds")), cx, |_, cx| {
            (Rc::new(Cell::new(Bounds::<Pixels>::default())), cx.focus_handle())
        });
        let (measured, focus) = state.read(cx).clone();
        let bounds = measured.get();
        let viewport = w.viewport_size();
        let above = bounds.top();
        let below = viewport.height - bounds.bottom();
        let rem = w.rem_size();
        let gap = rem * GAP;
        let space = above.max(below) - gap - px(WINDOW_MARGIN) - rem * (GAP * 2.);
        let height = space.min(rem * MAX_HEIGHT).max(rem * ROW_HEIGHT);
        let width = bounds.size.width.max(rem * MIN_WIDTH).min(viewport.width - px(WINDOW_MARGIN * 2.));
        let right = bounds.left() + width + px(WINDOW_MARGIN) > viewport.width;
        let anchor = match (above > below, right) {
            (true, true) => Anchor::BottomRight,
            (true, false) => Anchor::BottomLeft,
            (false, true) => Anchor::TopRight,
            (false, false) => Anchor::TopLeft,
        };
        let full = self.trigger.style().size.width == StyleRefinement::default().w_full().size.width;
        Popover::new(id)
            .anchor(anchor)
            .offset(gap)
            .min_w_0()
            .max_w_full()
            .when(full, |v| v.w_full())
            .trigger_with(move |open, _, _| {
                div()
                    .min_w_0()
                    .max_w_full()
                    .when(full, |v| v.w_full())
                    .on_prepaint(move |rect, _, _| measured.set(rect))
                    .child(self.trigger.track_focus(&focus).open(open).aria_expanded(open))
                    .on_mouse_down(MouseButton::Left, move |_, w, cx| focus.focus(w, cx))
                    .into_any_element()
            })
            .content(move |_, w, cx| {
                let mut options = Options::default();
                (self.build)(&mut options);
                options.render((self.label, width, height), w, cx)
            })
    }
}

impl Options {
    fn render(
        self,
        (label, width, height): (SharedString, Pixels, Pixels),
        w: &mut Window,
        cx: &mut Context<PopoverState>,
    ) -> AnyElement {
        let rem = w.rem_size();
        let wide = self.0.iter().any(|o| o.icon.is_some());
        let inset = rem * if wide { ROW_INSET + ICON_SPACE } else { ROW_INSET };
        let lengths: Vec<_> = self.0.iter().map(|o| text_width(&o.name, w, cx)).collect();
        let longest = lengths.iter().copied().max().unwrap_or_default();
        let width = width.max((longest + inset).min(rem * MAX_WIDTH));
        let width = width.min(w.viewport_size().width - px(WINDOW_MARGIN * 2.));
        let mut menu = Menu::default();
        let current = self.0.iter().position(|row| row.checked);
        menu.initial_selection(current);
        for (row, length) in self.0.into_iter().zip(lengths) {
            let item = row.view(&menu, length > width - inset, cx);
            menu.push(item, w, cx);
        }
        if menu.is_empty() {
            menu.heading("暂无可选项", cx);
        }
        menu.render_in((label, width, height), w, cx)
    }
}

fn text_width(label: &SharedString, w: &Window, cx: &App) -> Pixels {
    let run = TextRun {
        len: label.len(),
        font: crate::dialog_controls::font(),
        color: cx.theme().popover_foreground,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    w.text_system().shape_line(label.clone(), w.rem_size() * LABEL_SIZE, &[run], None).width
}

impl OptionRow {
    fn view(
        self,
        menu: &Menu,
        long: bool,
        cx: &Context<PopoverState>,
    ) -> gpui_kit::base::Button {
        let Self { name, checked, disabled, icon, pick } = self;
        let tip = name.clone();
        let row = menu
            .row(name.clone(), cx, move |w, cx| {
                if !checked {
                    pick(w, cx);
                }
            })
            .disabled(disabled)
            .children(icon.map(|i| i.flex_shrink_0().size_4().text_color(secondary(cx))))
            .child(div().min_w_0().flex_1().truncate().child(name))
            .when(long, |b| b.tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx)));
        radio(row, checked, cx)
    }
}
