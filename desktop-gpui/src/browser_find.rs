use super::*;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    ActiveTheme, IconName, Sizable,
};

impl Browser {
    pub(super) fn toggle_find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.find.take().is_some() {
            self.address.update(cx, |f, cx| f.focus(w, cx));
        } else {
            let field = cx.new(|cx| InputState::new(w, cx).placeholder("输入要查找的文字"));
            cx.subscribe_in(&field, w, |b, _, event, _, cx| {
                if let InputEvent::PressEnter { shift, .. } = event {
                    b.find_match(*shift, cx);
                }
            })
            .detach();
            field.update(cx, |f, cx| f.focus(w, cx));
            self.find = Some(field);
        }
        cx.notify();
    }

    fn run_page_script(&mut self, script: &str, cx: &mut Context<Self>) {
        let page = self.state.active.as_ref().and_then(|id| self.pages.get(id));
        if let Some(Err(error)) = page.map(|p| p.read(cx).raw().evaluate_script(script)) {
            self.error = Some(error.to_string());
            cx.notify();
        }
    }

    fn find_match(&mut self, backwards: bool, cx: &mut Context<Self>) {
        let Some(field) = &self.find else { return };
        let query = field.read(cx).value();
        if !query.is_empty() {
            let text = json!(query.as_str());
            self.run_page_script(&format!("window.find({text},false,{backwards},true)"), cx);
        }
    }

    pub(super) fn find_bar(&self, field: &Entity<InputState>, cx: &Context<Self>) -> Div {
        let mut row = h_flex()
            .h(px(36.))
            .px_2()
            .gap_1()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .on_key_down(cx.listener(|b, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape"
                    && !b
                        .find
                        .as_ref()
                        .is_some_and(|q| q.update(cx, |f, cx| f.marked_text_range(w, cx).is_some()))
                {
                    b.toggle_find(w, cx);
                    cx.stop_propagation();
                }
            }))
            .child(div().flex_1().min_w_0().child(Input::new(field).small().aria_label("输入要查找的文字")));
        for (label, icon, backwards) in
            [("上一个匹配", IconName::ArrowUp, true), ("下一个匹配", IconName::ArrowDown, false)]
        {
            row = row.child(
                Button::new(label)
                    .ghost()
                    .small()
                    .icon(icon)
                    .tooltip(label)
                    .accessibility_label(label)
                    .on_click(cx.listener(move |b, _, _, cx| b.find_match(backwards, cx))),
            );
        }
        row.child(
            Button::new("stop-page")
                .ghost()
                .small()
                .icon(IconName::Square)
                .tooltip("停止加载")
                .accessibility_label("停止加载")
                .on_click(cx.listener(|b, _, _, cx| b.run_page_script("window.stop()", cx))),
        )
    }
}
