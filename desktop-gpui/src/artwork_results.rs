use crate::choice_menu::ChoiceMenu;
use super::*;
use crate::{preview::Preview, service::Service, workspace_pages::artwork::Artwork};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        Sizable,
    },
};

#[path = "artwork_header.rs"]
mod header;
#[cfg(windows)]
#[path = "artwork_layers.rs"]
pub(super) mod layers;

impl Batch {
    pub(crate) fn buttons(&self, owner: &WeakEntity<Workspace>, cx: &App) -> Option<Div> {
        if self.0.is_empty() {
            return None;
        }
        let c = Colors::get(cx);
        let mut row = h_flex().min_w_0().flex_wrap().gap_2();
        for (index, result) in self.0.iter().enumerate() {
            let (name, icon) = match result.as_ref() {
                ResultView::Layers { urls, .. } => (format!("预览 {} 个图层", urls.len()), IconName::Layers),
                ResultView::File { kind, .. } => (
                    format!("预览 {}", kind.to_uppercase()),
                    if *kind == "gif" { IconName::Film } else { IconName::FileImage },
                ),
            };
            let owner = owner.clone();
            let results = self.clone();
            let label = if self.0.len() > 1 { format!("{name} {}", index + 1) } else { name.clone() };
            row = row.child(
                gpui_kit::base::Button::new(("design-result", index))
                    .flex().items_center().border_1().border_color(c.border)
                    .rounded(px(10.))
                    .max_w_full()
                    .px_3()
                    .py_2()
                    .h_9()
                    .gap_2()
                    .text_xs()
                    .bg(c.background)
                    .accessibility_label(label)
                    .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new("在右侧查看").build(w,cx))
                    .hover(move |b| b.bg(c.muted))
                    .focus_visible(move |b| b.border_color(c.primary).shadow(vec![
                        BoxShadow::new(px(0.),px(0.),c.primary.opacity(0.5)).spread_radius(px(2.))
                    ]))
                    .child(Icon::from(icon).size_4().text_color(c.muted_fg))
                    .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name))
                    .when(self.0.len() > 1, |b| b.child(div().text_color(c.muted_fg).child((index + 1).to_string())))
                    .child(Icon::from(IconName::ChevronRight).size_3p5().text_color(c.muted_fg))
                    .on_click(move |_, w, cx| {
                        let _ =
                            owner.update(cx, |s, cx| s.open_design(Target::Generated(results.clone(), index), w, cx));
                    }),
            );
        }
        Some(row)
    }
}

enum Target {
    Generated(Batch, usize),
    File(Value),
}

enum Body {
    List(AnyView),
    Viewer(Entity<Artwork>),
    #[cfg(windows)]
    Layers(Entity<layers::Stack>),
    Unavailable,
}

pub(crate) struct DesignPanel {
    owner: WeakEntity<Workspace>,
    api: Service,
    target: Target,
    pub(crate) expanded: bool,
    body: Body,
    previous: Option<AnyView>,
}

impl Workspace {
    pub(crate) fn show_new_artwork(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.auxiliary_open || self.browser.as_ref().is_some_and(|b| b.read(cx).opened()) {
            if self.preview.as_ref().is_some_and(|p| p.panel().is_some()) {
                self.preview.take();
            }
        }
        let Some(index) = self.tail.fresh_artwork.take() else { return };
        if self.dialog_count != 0
            || self.page_view.is_some()
            || self.auxiliary_open
            || self.preview.as_ref().is_some_and(|p| p.panel().is_none())
            || self.browser.as_ref().is_some_and(|b| b.read(cx).opened())
        {
            return;
        }
        self.open_design(Target::Generated(self.tail.artwork.clone(), index), w, cx);
    }

    pub(super) fn show_design_file(&mut self, source: Value, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.preview.as_ref().and_then(|p| p.panel()) {
            if matches!(panel.read(cx).body, Body::List(_)) {
                panel.update(cx, |p, cx| {
                    if let Body::List(list) = &p.body {
                        p.previous = Some(list.clone());
                    }
                    p.target = Target::File(source);
                    p.mount(w, cx);
                    cx.notify();
                });
                return;
            }
        }
        self.open_design(Target::File(source), w, cx);
    }

    fn open_design(&mut self, target: Target, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        if self.dialog_count != 0 || self.selected.is_none() || self.page_view.is_some() {
            return;
        }
        if let Some(browser) = &self.browser {
            if browser.read(cx).opened() {
                browser.update(cx, |b, cx| b.set_open(false, w, cx));
            }
        }
        if self.auxiliary_open {
            self.toggle_aux(w, cx);
        }
        self.file_task.take();
        let owner = cx.weak_entity();
        let panel = cx.new(|cx| {
            let mut panel =
                DesignPanel { owner, api, target, expanded: false, body: Body::Unavailable, previous: None };
            panel.mount(w, cx);
            panel
        });
        self.preview = Some(Preview::design(panel));
        cx.notify();
    }
}

impl DesignPanel {
    pub(crate) fn show(&mut self, shown: bool, cx: &mut App) {
        if let Body::Viewer(view) = &self.body {
            view.update(cx, |s, cx| s.show(shown, cx));
        }
    }

    fn mount(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let source = match &self.target {
            Target::File(source) => source.clone(),
            Target::Generated(batch, index) => {
                let Some(result) = batch.0.get(*index) else { return };
                match result.as_ref() {
                    ResultView::File { kind, url, frames } => json!({
                        "kind":kind, "title":kind.to_uppercase(), "src":url, "expectedFrames":frames
                    }),
                    ResultView::Layers { .. } => {
                        #[cfg(windows)]
                        {
                            self.body = Body::Layers(layers::Stack::open(result.clone(), self.api.clone(), cx));
                        }
                        return;
                    }
                }
            }
        };
        self.body = Body::Viewer(Artwork::open((&self.api, source), w, cx));
    }

    fn title(&self) -> String {
        match &self.target {
            Target::File(data) => data["title"].as_str().unwrap_or("设计预览").into(),
            Target::Generated(batch, index) => match batch.0.get(*index).map(|v| v.as_ref()) {
                Some(ResultView::File { kind, .. }) => kind.to_uppercase(),
                _ => "图层合成".into(),
            },
        }
    }

    fn picker(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let Target::Generated(batch, current) = &self.target else { return None };
        let count = batch.0.len();
        if count < 2 {
            return None;
        }
        let current = *current;
        let page = cx.weak_entity();
        Some(
            Button::new("artwork-selection")
                .outline()
                .small()
                .rounded(px(6.))
                .max_w_24()
                .label(format!("{} / {count}", current + 1))
                .dropdown_caret(true)
                .accessibility_label("选择结果")
                .choices("选择结果", move |menu| {
                    for index in 0..count {
                        let page = page.clone();
                        menu.option(format!("{} / {count}", index + 1), index == current, move |w, cx| {
                            let _ = page.update(cx, |panel, cx| panel.switch_result(index, w, cx));
                        });
                    }
                })
                .into_any_element(),
        )
    }

    fn switch_result(&mut self, next: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Target::Generated(batch, index) = &mut self.target else { return };
        if *index == next || next >= batch.0.len() {
            return;
        }
        *index = next;
        self.mount(w, cx);
        cx.notify();
    }

    fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let list =
            self.previous.take().or_else(|| self.owner.update(cx, |s, cx| s.artifact_sidebar(w, cx)).ok().flatten());
        if let Some(list) = list {
            self.body = Body::List(list);
            cx.notify();
        }
    }

    fn close(&self, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |s, cx| {
            s.preview.take();
            cx.notify();
        });
    }

    fn expand(&mut self, cx: &mut Context<Self>) {
        self.expanded = !self.expanded;
        let _ = self.owner.update(cx, |_, cx| cx.notify());
        cx.notify();
    }
}
