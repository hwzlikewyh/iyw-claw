use super::*;
use gpui_kit::{assets::IconName, component::Icon};
pub(super) struct Skills {
    api: Service,
    selected: usize,
    page: Option<AnyView>,
}
impl Skills {
    pub(super) fn new(api: Service, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut s = Self {
            api,
            selected: 0,
            page: None,
        };
        s.activate(0, w, cx);
        s
    }
    fn activate(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected == index && self.page.is_some() {
            return;
        }
        self.selected = index;
        let api = self.api.clone();
        self.page = Some(match index {
            0 => cx
                .new(|cx| skill_pack::SkillPack::new(api, skill_pack::Family::Office, w, cx))
                .into(),
            1 => cx
                .new(|cx| skill_pack::SkillPack::new(api, skill_pack::Family::Internet, w, cx))
                .into(),
            _ => cx.new(|cx| computer::Computer::new(api, w, cx)).into(),
        });
        cx.notify();
    }
}
impl Render for Skills {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut tabs = h_flex()
            .px_4()
            .py_2()
            .gap_1()
            .border_b_1()
            .border_color(c.border);
        for (index, (title, icon)) in [
            ("办公工具", IconName::FileStack),
            ("联网工具", IconName::Earth),
            ("电脑操作", IconName::MonitorCog),
        ]
        .into_iter()
        .enumerate()
        {
            let active = self.selected == index;
            tabs = tabs.child(
                gpui_kit::base::Button::new(("skill-pack-category", index))
                    .accessibility_label(title)
                    .role(Role::Tab)
                    .selected(active)
                    .h_9()
                    .px_2()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_1p5()
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.foreground.opacity(if active { 1. } else { 0.6 }))
                    .border_b_2()
                    .border_color(if active {
                        c.foreground
                    } else {
                        transparent_black()
                    })
                    .child(Icon::from(icon).size_4())
                    .child(title)
                    .on_click(cx.listener(move |s, _, w, cx| s.activate(index, w, cx))),
            );
        }
        v_flex()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .child(tabs)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .children(self.page.clone()),
            )
    }
}
