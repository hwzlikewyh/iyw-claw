use super::*;
use crate::dialog_controls::Metrics;
enum Row {
    File(Rc<PathBuf>, usize, usize),
    Notice(String, usize),
}
impl Directory {
    fn rows(&self, path: &Path, depth: usize, rows: &mut Vec<Row>) {
        let notice = match self.directories.get(path) {
            Some(Nodes::Ready(items)) if !items.is_empty() => {
                let parent = Rc::new(path.to_path_buf());
                for (index, item) in items.iter().enumerate() {
                    rows.push(Row::File(parent.clone(), index, depth));
                    if self.expanded.contains(&item.path) {
                        self.rows(&item.path, depth + 1, rows);
                    }
                }
                return;
            }
            Some(Nodes::Ready(_)) if depth == 0 => "当前工作区没有文件",
            Some(Nodes::Ready(_)) => "空文件夹",
            Some(Nodes::Failed(e)) => e.as_str(),
            _ => "正在加载文件…",
        };
        rows.push(Row::Notice(notice.to_owned(), depth));
    }

    fn tree(&self, cx: &Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        self.rows(Path::new(&self.project.path), 0, &mut rows);
        let owner = cx.weak_entity();
        uniform_list("workspace-files-tree", rows.len(), move |range, _, cx| {
            range
                .map(|i| match (&rows[i], owner.upgrade()) {
                    (Row::File(parent, index, depth), Some(view)) => view.update(cx, |d, cx| {
                        if let Some(Nodes::Ready(items)) = d.directories.get(parent.as_path()) {
                            if let Some(item) = items.get(*index) {
                                return d.row(item.clone(), (i, *depth), cx).into_any_element();
                            }
                        }
                        div().into_any_element()
                    }),
                    (Row::Notice(label, depth), _) => div()
                        .h_6()
                        .pl(px(8. + *depth as f32 * 16.))
                        .text_xs()
                        .truncate()
                        .child(label.clone())
                        .into_any_element(),
                    _ => div().into_any_element(),
                })
                .collect()
        })
        .size_full()
    }
    fn row(
        &self,
        item: Choice,
        (index, depth): (usize, usize),
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let c = Colors::get(cx);
        let selected = self.selected.as_ref() == Some(&item.path);
        let expanded = self.expanded.contains(&item.path);
        let glyph = if item.directory {
            if expanded {
                IconName::FolderOpen
            } else {
                IconName::Folder
            }
        } else {
            IconName::File
        };
        let path = item.path.clone();
        Button::new(("workspace-file", index))
            .accessibility_label(item.label.clone())
            .flex()
            .w_full()
            .h_6()
            .items_center()
            .gap_1()
            .pl(px(6. + depth as f32 * 16.))
            .rounded_md()
            .text_xs()
            .when(selected, |s| s.bg(c.muted))
            .hover(move |s| s.bg(c.muted))
            .child(Icon::from(glyph).size(px(14.)))
            .child(div().truncate().child(item.label.clone()))
            .on_click(cx.listener(move |d, _, w, cx| d.select(&item, w, cx)))
            .context_menu(move |menu, _, _| {
                let path = path.clone();
                menu.item(
                    PopupMenuItem::new("在文件管理器中显示")
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                )
            })
    }
    fn preview_body(&self, cx: &App) -> Div {
        match &self.preview {
            Preview::Notice(text) => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(Colors::get(cx).muted_fg)
                .child(text.clone()),
            Preview::Text(field, truncated) => v_flex()
                .size_full()
                .child(
                    div().flex_1().min_h_0().p_3().child(
                        Textarea::new(field)
                            .readonly(true)
                            .appearance(false)
                            .bordered(false)
                            .aria_label("文本预览")
                            .h_full()
                            .text_xs()
                            .font_family("Consolas"),
                    ),
                )
                .when(*truncated, |d| {
                    d.child(div().text_xs().p_2().child("文件较大，仅显示前 2 MB"))
                }),
            Preview::Rich(web) => div().size_full().child(web.clone()),
        }
    }
}

impl Render for Directory {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let narrow = w.viewport_size().width < px(800.);
        let title = self
            .selected
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "文件预览".into());
        let tree = v_flex()
            .p_2()
            .min_h_0()
            .min_w_0()
            .border_color(c.border)
            .bg(c.muted.opacity(0.1))
            .when(narrow, |d| d.h(relative(0.4)).pr_12().border_b_1())
            .when(!narrow, |d| d.w(px(272.)).border_r_1())
            .child(self.tree(cx));
        let pane = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                h_flex()
                    .h(px(44.))
                    .flex_shrink_0()
                    .px_3()
                    .pr_12()
                    .gap_2()
                    .border_b_1()
                    .border_color(c.border)
                    .child(Icon::from(IconName::FileCode).size(px(16.)))
                    .child(div().text_sm().truncate().child(title)),
            )
            .child(div().flex_1().min_h_0().child(self.preview_body(cx)));
        let frame = if narrow {
            v_flex()
        } else {
            h_flex().items_stretch()
        };
        frame
            .relative()
            .h(px(
                (f32::from(w.viewport_size().height) - 32.).clamp(1., 736.)
            ))
            .w_full()
            .overflow_hidden()
            .child(tree)
            .child(pane)
            .child(Metrics(1.).close().top(px(8.)).right(px(8.)))
    }
}
