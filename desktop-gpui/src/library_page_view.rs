use super::*;

fn page_arrow(id: &'static str, label: &'static str, next: bool, cx: &App) -> Button {
    let glyph = crate::sidebar_controls::icon(include_bytes!("../assets/dialog/ChevronRight.svg"), 16.)
        .transform(Transformation::rotate(percentage(if next { 0. } else { 0.5 })));
    Colors::get(cx).button(id, label, glyph)
        .size_8().rounded_full()
        .styles(|s| s.disabled(|b| b.opacity(0.45)))
}

impl Render for Library {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let width = if self.width > px(0.) {
            self.width
        } else {
            w.viewport_size().width
        };
        let narrow = width < px(768.);
        let view = cx.weak_entity();
        let measure = canvas(
            move |bounds, _, cx| {
                let _ = view.update(cx, |s, cx| {
                    if s.width != bounds.size.width {
                        s.width = bounds.size.width;
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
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
                    .hover(move|style|style.text_color(c.foreground))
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
        let header = v_flex()
            .px(if width < px(640.) {rems(1.)} else {rems(1.5)})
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
            .child(tabs);
        let mut pane = h_flex()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .overflow_hidden();
        if !narrow || self.folder_picker {
            pane = pane.child(self.folders(w, cx));
        }
        if !narrow || !self.folder_picker {
            pane = pane.child(self.file_area(narrow, cx));
        }
        v_flex()
            .relative()
            .size_full()
            .min_w_0()
            .bg(c.background)
            .font(crate::dialog_controls::font())
            .child(measure)
            .child(header.flex_shrink_0())
            .child(pane)
    }
}
impl Library {
    fn file_area(&self, narrow: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let path = self.folder_path();
        let hint = path.clone();
        let mut toolbar = h_flex()
            .justify_between()
            .gap_2()
            .child(div().id("current-folder-path").flex_1().min_w_0().truncate()
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
                .child(text(path)));
        if narrow {
            toolbar = toolbar.child(button("library-folder-picker", "选择文件夹", cx).on_click(
                cx.listener(|s, _, _, cx| {
                    s.folder_picker = true;
                    cx.notify();
                }),
            ));
        }
        toolbar = toolbar.child(
            Button::new("library-upload")
                .accessibility_label("上传文件")
                .h(px(34.))
                .flex()
                .gap_2()
                .px_3()
                .items_center()
                .rounded_full()
                .child(
                    gpui_kit::component::Icon::default()
                        .data(include_bytes!("../assets/dialog/Upload.svg"))
                        .size(px(15.)),
                )
                .child(text("上传"))
                .bg(c.foreground)
                .text_color(c.background)
                .hover(move |s| s.bg(c.foreground.opacity(0.86)))
                .focus_visible(move |s| s.bg(c.primary))
                .styles(|s| s.disabled(|v| v.opacity(0.5)))
                .disabled(self.folder.is_empty() || self.busy)
                .on_click(cx.listener(|s, _, w, cx| s.pick_uploads(w, cx))),
        );
        let mut body = v_flex()
            .flex_1()
            .h_full()
            .min_h_0()
            .min_w_0()
            .p_6()
            .gap_4()
            .child(toolbar.flex_shrink_0());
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
        body = body.child(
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
                ),
        );
        let mut rows = v_flex();
        if self.width >= px(1280.) {
            rows = rows.child(super::file_rows::column_headers(cx));
        }
        if self.loading {
            rows = rows.child(text("正在加载知识库…"));
        } else if self.files.list.is_empty() && self.error.is_empty() {
            rows = rows.child(div().p_6().text_center().child(text(
                if self.search.read(cx).value().is_empty() {
                    "当前文件夹还没有文件"
                } else {
                    "没有匹配的文件"
                },
            )));
        }
        for (i, file) in self.files.list.iter().enumerate() {
            rows = rows.child(self.file_row(i, file, cx));
        }
        body.child(
            div()
                .id("library-files")
                .border_1()
                .border_color(c.border)
                .rounded(px(7.))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(rows),
        )
        .when(!self.status_error.is_empty(), |v| {
            v.child(
                div()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text(format!("刷新文件状态失败 {}", self.status_error))),
            )
        })
        .child(self.pagination(cx).flex_shrink_0())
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
    pub(super) fn folder_path(&self) -> String {
        fn names(f: &Folder, id: &str) -> Option<Vec<String>> {
            if f.folder_id == id {
                return Some(vec![f.folder_name.clone()]);
            }
            let mut path = f.children.iter().find_map(|child| names(child, id))?;
            path.insert(0, f.folder_name.clone());
            Some(path)
        }
        self.tree
            .as_ref()
            .and_then(|t| t.folders.iter().find_map(|f| names(f, &self.folder)))
            .unwrap_or_default()
            .join(" / ")
    }
}
