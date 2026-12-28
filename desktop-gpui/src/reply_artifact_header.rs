use super::*;
use gpui_kit::assets::IconName;

const LOCATION_ACTIONS_WIDTH: f32 = 640.;

pub(super) fn radius(resource: bool, fullscreen: bool) -> f32 {
    if fullscreen {
        0.
    } else if resource {
        crate::motion::CONVERSATION_TOOLS_RADIUS
    } else {
        crate::motion::ARTIFACT_RADIUS
    }
}

impl Preview {
    pub(super) fn header(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let (_, icon, color) = self.item.visual();
        let title = self.item.display_name.clone();
        h_flex()
            .h(px(48.))
            .flex_shrink_0()
            .px_3()
            .pr_12()
            .gap_2()
            .border_b_1()
            .border_color(c.border)
            .when(self.collection.is_some() && !self.fullscreen && !Collection::split(w), |v| {
                let back = crate::reply_artifacts::view::artifact_label("backToList");
                v.child(self.header_button(("artifact-back", back, IconName::ArrowLeft), cx)
                    .on_click(cx.listener(|s,_,w,cx|s.back_to_list(w,cx))))
            })
            .child(
                h_flex()
                    .size(px(32.))
                    .rounded(px(8.))
                    .justify_center()
                    .bg(rgb(color))
                    .child(Icon::from(icon).size(px(16.)).text_color(white())),
            )
            .child(
                div()
                    .id("artifact-header-title")
                    .tooltip(move |w, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(w, cx)
                    })
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(self.item.display_name.clone())),
            )
            .child(self.header_actions(w, cx))
    }
    fn header_actions(&self, w: &Window, cx: &Context<Self>) -> Div {
        let controls = h_flex().flex_shrink_0().gap_1();
        controls
            .when(w.viewport_size().width >= px(LOCATION_ACTIONS_WIDTH), |v| {
                self.location_actions(v, cx)
            })
            .child(self.more_menu(cx))
            .child(self.fullscreen_control(w, cx))
    }

    fn location_actions(&self, controls: Div, cx: &Context<Self>) -> Div {
        let path = self.item.path.clone();
        controls
            .child(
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
    }
    fn fullscreen_control(&self, w: &Window, cx: &Context<Self>) -> Div {
        let (label, icon) = if self.fullscreen {
            ("退出预览全屏", IconName::Minimize2)
        } else {
            ("预览全屏", IconName::Maximize2)
        };
        h_flex()
            .gap_1()
            .ml_1()
            .pl_2()
            .border_l_1()
            .border_color(Colors::get(cx).border)
            .child(
                self.header_button(("artifact-fullscreen", label, icon), cx)
                    .aria_toggled(self.fullscreen.into())
                    .on_click(cx.listener(|s, _, w, cx| s.toggle_fullscreen(w, cx))),
            )
            .when(self.fullscreen, |v| v.child(self.system_fullscreen(w, cx)))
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
    fn toggle_fullscreen(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.fullscreen {
            self.restore_window(w);
        }
        self.fullscreen = !self.fullscreen;
        if let Some(body) = &self.body {
            body.set_radius(radius(self.resource, self.fullscreen), cx);
        }
        self.sync_collection(w, cx);
        if let Some(modal) = &self.modal {
            let _ = modal.update(cx, |m, cx| m.set_layout(self.layout(), cx));
        }
        cx.notify();
    }
}

pub(super) fn watch(
    body: &Option<FileContent>,
    resource: bool,
    w: &mut Window,
    cx: &mut Context<Preview>,
) {
    #[cfg(windows)]
    if let Some(FileContent::Html(doc)) = body {
        crate::html_document::HtmlDocument::observe_header(doc, cx);
    }
    if let Some(content) = body {
        content.set_radius(radius(resource, false), cx);
    }
    cx.on_release_in(w, |s, w, _| s.restore_window(w)).detach();
    cx.observe_window_bounds(w, |s, w, cx| {
        s.sync_collection(w, cx);
        if s.fullscreen {
            if !w.is_fullscreen() {
                s.owns_fullscreen = false;
            }
            cx.notify();
        }
    })
    .detach();
}

impl Preview {
    fn restore_window(&mut self, w: &Window) {
        if std::mem::take(&mut self.owns_fullscreen) && w.is_fullscreen() {
            w.toggle_fullscreen();
        }
    }

    fn system_fullscreen(&self, w: &Window, cx: &Context<Self>) -> Button {
        let active = w.is_fullscreen();
        let (label, icon) = if active {
            ("退出系统全屏", IconName::Minimize)
        } else {
            ("系统全屏", IconName::Fullscreen)
        };
        self.header_button(("artifact-system-fullscreen", label, icon), cx)
            .aria_toggled(active.into())
            .on_click(cx.listener(|s, _, w, cx| {
                s.owns_fullscreen = !w.is_fullscreen();
                w.toggle_fullscreen();
                cx.notify();
            }))
    }

    #[cfg(windows)]
    pub(super) fn document_bar(&self, cx: &App) -> Option<Div> {
        let FileContent::Html(doc) = self.body.as_ref()? else {
            return None;
        };
        let c = Colors::get(cx);
        let title = doc.read(cx).title.clone().unwrap_or_else(|| {
            std::path::Path::new(&self.item.path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
        let hint = title.clone();
        Some(
            h_flex()
                .h_9()
                .px_3()
                .gap_3()
                .flex_shrink_0()
                .border_b_1()
                .border_color(c.border)
                .bg(c.muted.opacity(0.2))
                .child(
                    div()
                        .id("artifact-document-title")
                        .role(Role::Heading)
                        .aria_label(title.clone())
                        .tooltip(move |w, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx)
                        })
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.foreground.opacity(0.8))
                        .child(text(title)),
                )
                .children(crate::html_document::HtmlDocument::mode_controls(doc, cx)),
        )
    }

    #[cfg(not(windows))]
    pub(super) fn document_bar(&self, _cx: &App) -> Option<Div> {
        None
    }
}
