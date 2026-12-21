use super::*;
use gpui_kit::assets::IconName;

impl Preview {
    pub(super) fn header(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let (kind, icon) = super::super::view::artifact_type(&self.item);
        let title = self.item.display_name.clone();
        h_flex()
            .h(px(48.))
            .flex_shrink_0()
            .px_3()
            .pr_12()
            .gap_2()
            .border_b_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .size(px(32.))
                    .rounded(px(8.))
                    .justify_center()
                    .bg(super::super::view::artifact_color(kind))
                    .child(Icon::from(icon).size(px(16.)).text_color(white())),
            )
            .child(
                div()
                    .id("artifact-header-title")
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(w, cx))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(self.item.display_name.clone())),
            )
            .child(self.header_actions(cx))
    }
    fn header_actions(&self, cx: &Context<Self>) -> Div {
        let path = self.item.path.clone();
        let controls = h_flex().flex_shrink_0().gap_1();
        #[cfg(windows)]
        let controls = controls.children(self.reader_button(cx));
        controls.child(
                self.header_button(
                    ("artifact-open", "使用默认应用打开", IconName::ExternalLink),
                    cx,
                )
                .disabled(self.item.status != "available")
                .on_click(cx.listener(|s, _, _, cx| s.open(cx))),
            )
            .child(
                self.header_button(
                    (
                        "artifact-reveal",
                        "在文件管理器中显示",
                        IconName::FolderSearch,
                    ),
                    cx,
                )
                .disabled(self.item.kind == "url" || self.item.status != "available")
                .on_click(move |_, _, cx| cx.reveal_path(std::path::Path::new(&path))),
            )
            .child(self.more_menu(cx))
            .child(self.fullscreen_control(cx))
    }
    fn fullscreen_control(&self, cx: &Context<Self>) -> Div {
        let (label, icon) = if self.fullscreen {
            ("退出预览全屏", IconName::Minimize2)
        } else {
            ("预览全屏", IconName::Maximize2)
        };
        div()
            .ml_1()
            .pl_2()
            .border_l_1()
            .border_color(Colors::get(cx).border)
            .child(
                self.header_button(("artifact-fullscreen", label, icon), cx)
                    .aria_toggled(self.fullscreen.into())
                    .on_click(cx.listener(|s, _, _, cx| s.toggle_fullscreen(cx))),
            )
    }
    pub(super) fn header_button(
        &self,
        (key, label, icon): (&'static str, &'static str, IconName),
        cx: &Context<Self>,
    ) -> Button {
        let c = Colors::get(cx);
        Button::new(key)
            .accessibility_label(label)
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(label).build(w, cx))
            .size_8()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_color(c.muted_fg)
            .hover(move |v| v.bg(c.muted).text_color(c.foreground))
            .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
            .active(move |v| v.bg(c.primary.opacity(0.12)))
            .styles(|s| s.disabled(|v| v.opacity(0.45)))
            .child(Icon::from(icon).size(px(16.)))
    }
    fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        self.fullscreen = !self.fullscreen;
        if let Some(body) = &self.body {
            body.set_radius(if self.fullscreen { 0. } else { 26. }, cx);
        }
        if let Some(modal) = &self.modal {
            let _ = modal.update(cx, |m, cx| {
                m.set_layout(
                    if self.fullscreen {
                        DialogLayout::FileFullscreen
                    } else if self.resource {
                        DialogLayout::ConversationTools
                    } else {
                        DialogLayout::Artifact
                    },
                    cx,
                )
            });
        }
        cx.notify();
    }
}

#[cfg(windows)]
impl Preview {
    fn reader_button(&self, cx: &Context<Self>) -> Option<Button> {
        let FileContent::Html(html) = self.body.as_ref()? else { return None };
        if !html.read(cx).can_read_native() { return None; }
        let document = html.downgrade();
        Some(self.header_button(("artifact-reader", "原生阅读", IconName::BookOpenText), cx)
            .on_click(move |_, w, cx| {
                let _ = document.update(cx, |s,cx|s.read_native(w,cx));
            }))
    }
}
