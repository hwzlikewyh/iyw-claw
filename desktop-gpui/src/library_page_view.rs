use super::*;
use gpui_kit::base::ElementExt;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct LibraryLayout {
    compact_padding: bool,
    folder_picker: bool,
    pub(super) table: bool,
}

impl LibraryLayout {
    pub(super) fn for_width(width: Pixels) -> Self {
        // 对齐原页面的 sm、md、xl，侧栏和预览分屏占用的宽度不计入可用空间。
        Self {
            compact_padding: width < px(640.),
            folder_picker: width < px(768.),
            table: width >= px(1280.),
        }
    }

    fn padding(self) -> Rems {
        rems(if self.compact_padding { 1. } else { 1.5 })
    }
}

fn page_arrow(id: &'static str, label: &'static str, next: bool, cx: &App) -> Button {
    let glyph = crate::sidebar_controls::icon(include_bytes!("../assets/dialog/ChevronRight.svg"), 16.)
        .transform(Transformation::rotate(percentage(if next { 0. } else { 0.5 })));
    Colors::get(cx).button(id, label, glyph)
        .size_8().rounded_full()
        .styles(|s| s.disabled(|b| b.opacity(0.45)))
}

impl Render for Library {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = self.layout;
        let view = cx.weak_entity();
        let mut pane = h_flex().flex_1().min_h_0().items_stretch().overflow_hidden();
        if !layout.folder_picker {
            pane = pane.child(self.folders((w.viewport_size().height - px(136.), false), cx));
        }
        v_flex()
            .relative()
            .size_full()
            .min_w_0()
            .bg(Colors::get(cx).background)
            .font(crate::dialog_controls::font())
            .child(self.header(cx).flex_shrink_0())
            .child(pane.child(self.file_area(cx)))
            .on_prepaint(move |bounds, w, _| {
                let next = LibraryLayout::for_width(bounds.size.width);
                if next != layout {
                    // 预绘制中 notify 不会唤醒空闲窗口，只在跨断点时请求下一帧。
                    w.on_next_frame(move |_, cx| {
                        let _ = view.update(cx, |s, cx| s.apply_layout(next, cx));
                    });
                }
            })
    }
}

impl Library {
    fn apply_layout(&mut self, layout: LibraryLayout, cx: &mut Context<Self>) {
        if self.layout != layout {
            self.layout = layout;
            cx.notify();
        }
    }

    fn categories(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut tabs = h_flex().id("library-categories").role(Role::TabList).aria_label("知识库分类")
            .mt(px(16.)).gap(px(24.));
        for (i, label) in ["知识库", "客户库"].into_iter().enumerate() {
            tabs = tabs.child(
                Button::new(("library-category", i))
                    .accessibility_label(label)
                    .role(Role::Tab).aria_selected(i == self.category as usize)
                    .h(px(40.))
                    .px_1()
                    .pb_2()
                    .flex()
                    .items_end()
                    .border_b_2()
                    .border_color(transparent_black())
                    .text_sm()
                    .line_height(px(20.))
                    .text_color(if i == self.category as usize {
                        c.foreground
                    } else {
                        c.muted_fg
                    })
                    .child(text(label))
                    .hover(move |style| style.text_color(c.foreground))
                    .focus_visible(move |style| style.bg(c.muted).text_color(c.primary_text()))
                    .disabled(self.busy)
                    .when(i == self.category as usize, |b| {
                        b.font_weight(FontWeight::MEDIUM).border_color(c.foreground)
                    })
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.category == i as u8 {
                            return;
                        }
                        s.category = i as u8;
                        s.tree = None;
                        s.files = Files::default();
                        s.folder.clear();
                        s.collapsed.clear();
                        s.search.update(cx, |i, cx| i.set_value("", w, cx));
                        s.load_tree(cx);
                    })),
            );
        }
        tabs
    }

    fn header(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        v_flex()
            .px(self.layout.padding())
            .pt_5()
            .border_b_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .h(px(28.))
                    .gap(px(10.))
                    .child(
                        crate::sidebar_controls::icon(crate::chrome::TOOL_ICONS[3], 20.)
                            .text_color(c.muted_fg),
                    )
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text("知识库")),
                    ),
            )
            .child(self.categories(cx))
    }

    fn file_area(&self, cx: &Context<Self>) -> Div {
        let mut body = v_flex()
            .flex_1()
            .h_full()
            .min_h_0()
            .min_w_0()
            .p(self.layout.padding())
            .gap_4()
            .child(self.folder_toolbar(self.layout.folder_picker, cx).flex_shrink_0());
        if !self.error.is_empty() {
            body = body.child(
                h_flex().gap_2().child(text(self.error.clone())).child(
                    button("library-retry", "重试", cx)
                        .on_click(cx.listener(|s, _, _, cx| s.load_tree(cx))),
                ),
            );
        }
        if self.folder.is_empty() {
            return body.child(text(if self.loading {
                "正在加载知识库…"
            } else if self.tree.is_some() {
                "当前库暂无可用文件夹。"
            } else {
                ""
            }));
        }
        body.child(self.file_search(cx))
            .child(self.file_list(cx))
            .when(!self.status_error.is_empty(), |v| {
                v.child(
                    div()
                        .text_xs()
                        .text_color(Colors::get(cx).muted_fg)
                        .child(text(format!("刷新文件状态失败 {}", self.status_error))),
                )
            })
            .child(self.pagination(cx).flex_shrink_0())
    }

    fn file_search(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .justify_between()
            .flex_shrink_0()
            .gap_3()
            .child(
                div().flex_1().max_w(px(384.)).child(
                    Input::new(&self.search)
                        .prefix(crate::sidebar_controls::icon(
                            include_bytes!("../assets/settings/Search.svg"),
                            15.,
                        ))
                        .rounded_full()
                        .aria_label("搜索当前目录的文件名"),
                ),
            )
            .child(
                button("library-refresh", "刷新", cx)
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, _, cx| s.load_tree(cx))),
            )
    }

    fn file_list(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut rows = v_flex();
        if self.loading {
            rows = rows.child(text("正在加载知识库…"));
        } else if self.files.list.is_empty() && self.error.is_empty() {
            let searching = !self.search.read(cx).value().is_empty();
            rows = rows.child(super::file_rows::empty(searching, cx));
        } else {
            for (i, file) in self.files.list.iter().enumerate() {
                rows = rows.child(self.file_row(i, file, cx));
            }
        }
        v_flex()
            .border_1()
            .border_color(c.border)
            .rounded(px(8.))
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .when(self.layout.table && !self.files.list.is_empty() && !self.loading, |v| {
                v.child(super::file_rows::column_headers(cx))
            })
            .child(div().id("library-files").flex_1().min_h_0().overflow_y_scroll().child(rows))
    }

    fn pagination(&self, cx: &Context<Self>) -> Div {
        let start = if self.files.total == 0 {
            0
        } else {
            (self.page - 1) * PAGE_SIZE + 1
        };
        h_flex()
            .gap_2()
            .child(div().flex_1().text_xs().child(text(format!(
                "{}–{} / {} 个文件",
                start,
                (self.page * PAGE_SIZE).min(self.files.total),
                self.files.total
            ))))
            .child(
                page_arrow("prev-files", "上一页", false, cx)
                    .disabled(self.page <= 1 || self.loading)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.page -= 1;
                        s.load_files(Duration::ZERO, cx);
                    })),
            )
            .child(text(format!("第 {} 页", self.page)))
            .child(
                page_arrow("next-files", "下一页", true, cx)
                    .disabled(self.page * PAGE_SIZE >= self.files.total || self.loading)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.page += 1;
                        s.load_files(Duration::ZERO, cx);
                    })),
            )
    }
}
