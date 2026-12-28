use super::*;
use crate::{appearance::Colors, dialog_controls::text, preview_zoom::action};
use gpui_kit::{
    assets::IconName,
    component::{Icon, Sizable, TitleBar},
    prelude::FluentBuilder,
};

const TITLE_HEIGHT: f32 = 48.;
const COMPACT_WIDTH: f32 = 620.;

pub(crate) fn open_window(initial: Option<PathBuf>, replay: bool, cx: &mut App) {
    let standalone = initial.is_some();
    let options = if standalone {
        crate::window_geometry::options(
            None,
            (size(px(1060.), px(860.)), size(px(370.), px(360.))),
            cx,
        )
    } else {
        WindowOptions::default()
    };
    crate::window_geometry::open(
        options,
        cx,
        move |window, cx| {
            window.set_window_title(if standalone {
                "文件预览"
            } else {
                "原助理 · GPUI"
            });
            cx.new(|cx| {
                let mut shell = Shell::open(standalone, window, cx);
                if replay {
                    shell.replay(cx);
                }
                if let Some(path) = initial {
                    shell.load(path, window, cx);
                }
                shell
            })
        },
        |result, cx| crate::window_started(result.map(|(w, _)| (w, None)), cx),
    );
}

pub(super) fn apply_display(window: &mut Window, cx: &mut Context<Shell>) {
    crate::display_preferences::Display::load(cx);
    crate::appearance::Preferences::load().apply(window, cx);
    #[cfg(windows)]
    if let Err(error) = crate::desktop_brand::apply(window, cx) {
        eprintln!("文件预览窗口图标加载失败：{error}");
    }
    cx.observe_window_appearance(window, |_, w, cx| {
        let prefs = crate::appearance::Preferences::selected(cx);
        if prefs.mode == crate::appearance::Appearance::System {
            prefs.apply(w, cx);
            cx.notify();
        }
    })
    .detach();
}

impl Shell {
    pub(super) fn document_window(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = Colors::get(cx);
        let body = match &self.preview {
            Some(preview) => div().size_full().min_h_0().child(preview.element()),
            None if self.pending_file.is_some() => {
                crate::native_text_preview::loading("正在读取文件", cx)
            }
            None => self.empty_document(cx),
        };
        v_flex()
            .size_full()
            .font(crate::dialog_controls::font())
            .bg(c.background)
            .text_color(c.foreground)
            .child(self.document_bar(w, cx))
            .child(div().flex_1().min_h_0().min_w_0().child(body))
            .when(self.preview.is_some() && !self.status.is_empty(), |view| {
                view.child(
                    div()
                        .px_4()
                        .py_2()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .border_t_1()
                        .border_color(c.border)
                        .child(self.status.clone()),
                )
            })
    }

    fn document_bar(&self, w: &mut Window, cx: &mut Context<Self>) -> TitleBar {
        let c = Colors::get(cx);
        let narrow = w.viewport_size().width < px(COMPACT_WIDTH);
        let heading = self.heading_or_placeholder(!narrow, cx);
        let logo = crate::brand_icon::render(w, cx);
        let mut row = h_flex()
            .absolute()
            .inset_0()
            .min_w_0()
            .size_full()
            .gap_2()
            .px_3()
            .child(logo)
            .child(heading)
            .when(self.preview.is_some(), |v| {
                v.child(self.open_document(narrow, cx).occlude())
            });
        #[cfg(windows)]
        if crate::tray::available(cx) && !narrow {
            row = row.child(
                action(("file-minimize", "收起到托盘", IconName::ArrowDown), cx)
                    .occlude()
                    .on_click(|_, w, _| crate::tray::set_visible(w, false)),
            );
        }
        if self.preview.is_some() {
            row = row.child(
                action(("close-file", "关闭预览", IconName::PanelRightClose), cx)
                    .flex_shrink_0()
                    .occlude()
                    .hover(move |s| s.text_color(c.danger()).bg(c.muted))
                    .on_click(cx.listener(|s, _, w, cx| {
                        w.set_window_title("文件预览");
                        s.close_preview(cx);
                    })),
            );
        }
        TitleBar::new()
            .h(px(TITLE_HEIGHT))
            .border_b_1()
            .border_color(c.border)
            // 避免长文档名参与 Kit 内层拖拽区域的最小宽度计算，先为系统按钮留位。
            .child(div().relative().flex_1().min_w_0().h_full().child(row))
    }

    #[cfg(windows)]
    pub(super) fn watch_html(&self, preview: &Preview, w: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = preview.html_document() else {
            return;
        };
        let mut previous = doc.read(cx).header_state();
        cx.observe_in(doc, w, move |s, doc, w, cx| {
            let Some(preview) = &s.preview else { return };
            if preview.html_document() != Some(&doc) {
                return;
            }
            let state = doc.read(cx);
            if previous.0 == state.title && previous.1 == state.mode_status() {
                return;
            }
            if s.standalone && previous.0 != state.title {
                w.set_window_title(state.title.as_deref().unwrap_or(&preview.title));
            }
            previous = state.header_state();
            cx.notify();
        })
        .detach();
    }

    fn heading_or_placeholder(&self, expanded: bool, cx: &App) -> Div {
        if let Some(preview) = &self.preview {
            preview.document_heading(expanded, cx)
        } else {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .child(text("文件预览"))
        }
    }

    fn open_document(&self, compact: bool, cx: &Context<Self>) -> Button {
        Button::new("open-document")
            .ghost()
            .small()
            .rounded_full()
            .flex_shrink_0()
            .h_8()
            .icon(Icon::from(IconName::FolderOpen).size_4())
            .accessibility_label("打开文件")
            .tooltip("打开文件")
            .when(!compact, |b| b.label("打开文件"))
            .when(compact, |b| b.w_8())
            .on_click(cx.listener(|s, _, w, cx| s.pick_file(w, cx)))
    }

    fn empty_document(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let message = if self.status.is_empty() {
            "选择要预览的文件"
        } else {
            self.status.as_str()
        };
        v_flex()
            .size_full()
            .p_5()
            .gap_3()
            .items_center()
            .justify_center()
            .child(
                Icon::from(IconName::FileText)
                    .size_8()
                    .text_color(c.muted_fg),
            )
            .child(
                div()
                    .text_sm()
                    .text_center()
                    .text_color(c.muted_fg)
                    .child(text(message.to_owned())),
            )
            .child(
                Button::new("choose-document")
                    .outline()
                    .rounded_full()
                    .label("选择文件")
                    .accessibility_label("选择文件")
                    .on_click(cx.listener(|s, _, w, cx| s.pick_file(w, cx))),
            )
    }
    pub(super) fn preview_pane(
        &self,
        preview: &Preview,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(
                h_flex().gap_2().p_2().child(preview.heading(cx)).child(
                    crate::preview_zoom::action(
                        ("close-file", "关闭预览", gpui_kit::assets::IconName::X),
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.close_preview(cx))),
                ),
            )
            .child(div().flex_1().min_h_0().child(preview.element()))
    }
}
