use super::*;
use crate::dialog_controls::Metrics;
const TREE_INDENT: f32 = 1.25;
const TREE_PADDING: f32 = 0.5;
const TREE_ICON: f32 = 1.;

pub(super) enum Row {
    File(Rc<PathBuf>, usize, usize),
    Notice(String, usize),
}
fn file_icons(directory: bool, expanded: bool, c: Colors) -> (AnyElement, AnyElement) {
    let glyph = match (directory, expanded) {
        (true, true) => IconName::FolderOpen,
        (true, false) => IconName::Folder,
        _ => IconName::File,
    };
    let arrow = if directory {
        let rotation = if expanded { 0.25 } else { 0. };
        Icon::from(IconName::ChevronRight)
            .size(rems(TREE_ICON))
            .flex_shrink_0()
            .text_color(c.muted_fg)
            .transform(Transformation::rotate(percentage(rotation)))
            .into_any_element()
    } else {
        div().size(rems(TREE_ICON)).flex_shrink_0().into_any_element()
    };
    let icon = Icon::from(glyph)
        .size(rems(TREE_ICON))
        .flex_shrink_0()
        .text_color(if directory { rgb(0x3b82f6).into() } else { c.muted_fg });
    (arrow, icon.into_any_element())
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

    pub(super) fn rebuild_rows(&mut self) {
        let mut rows = Vec::new();
        self.rows(Path::new(&self.project.path), 0, &mut rows);
        self.visible_rows = Rc::new(rows);
    }

    fn tree(&self, cx: &Context<Self>) -> impl IntoElement {
        let rows = self.visible_rows.clone();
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
                        .pl(rems(TREE_PADDING + (*depth as f32 + 2.) * TREE_INDENT))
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
        let (arrow, icon) = file_icons(item.directory, expanded, c);
        let tooltip = item.label.clone();
        let path = item.path.clone();
        Button::new(("workspace-file", index))
            .accessibility_label(item.label.clone())
            .relative()
            .flex()
            .w_full()
            .h_6()
            .items_center()
            .justify_start()
            .gap_1()
            .pl(rems(TREE_PADDING + depth as f32 * TREE_INDENT))
            .pr_2()
            .rounded(px(4.))
            .text_xs()
            .when(selected, |s| s.bg(c.muted))
            .hover(move |s| s.bg(c.muted.opacity(0.5)))
            .children((0..depth).map(|level| {
                div()
                    .absolute()
                    .left(rems(TREE_PADDING + TREE_ICON / 2. + level as f32 * TREE_INDENT))
                    .top_0()
                    .bottom_0()
                    .border_l_1()
                    .border_color(c.border)
            }))
            .child(arrow)
            .child(icon)
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(w, cx))
            .child(div().min_w_0().line_height(rems(1.25)).truncate().child(item.label.clone()))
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
            Preview::Loading => crate::native_text_preview::loading("正在加载预览", cx),
            Preview::Notice(message) => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(Colors::get(cx).muted_fg)
                .child(message.clone()),
            Preview::Text(view) => div().size_full().child(view.clone()),
            Preview::Rich(web) => div().size_full().child(web.clone()),
            #[cfg(target_os = "windows")]
            Preview::Gif(gif) => div().size_full().child(gif.clone()),
            #[cfg(windows)]
            Preview::Pdf(pdf) => div().size_full().child(pdf.clone()),
            #[cfg(target_os = "windows")]
            Preview::Html(html) => div().size_full().child(html.clone()),
        }
    }
}

impl Directory {
    fn file_header(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        let filename = self.selected.as_ref().and_then(|p| p.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "文件预览".into());
        let (title, reader) = self.file_heading(filename, cx);
        let tooltip = title.clone();
        h_flex()
            .h(px(44.))
            .flex_shrink_0()
            .px_3()
            .pr_12()
            .gap_2()
            .border_b_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.15))
            .child(Icon::from(IconName::FileCode).size(px(16.)).text_color(c.muted_fg).flex_shrink_0())
            .child(
                div().id("directory-file-title")
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(w, cx))
                    .flex_1().min_w_0().text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.foreground.opacity(0.9))
                    .truncate()
                    .child(title),
            )
            .children(reader)
    }

    fn file_heading(&self, title: String, _cx: &App) -> (String, Option<Button>) {
        #[cfg(windows)]
        if let Preview::Html(document) = &self.preview {
            let html = document.read(_cx);
            let title = html.title.clone().unwrap_or(title);
            if !html.can_read_native() {
                return (title, None);
            }
            let c = Colors::get(_cx);
            let target = document.downgrade();
            let reader = Button::new("workspace-reader")
                .accessibility_label("原生阅读")
                .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new("原生阅读").build(w, cx))
                .size_7().flex_shrink_0().flex().items_center().justify_center().rounded_full()
                .text_color(c.muted_fg).hover(move |v| v.bg(c.muted).text_color(c.foreground))
                .child(Icon::from(IconName::BookOpenText).size(px(16.)))
                .on_click(move |_, w, cx| {
                    let _ = target.update(cx, |s, cx| s.read_native(w, cx));
                });
            return (title, Some(reader));
        }
        (title, None)
    }
}

impl Render for Directory {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let narrow = w.viewport_size().width < px(768.);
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
            .child(self.file_header(cx))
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
            .child(Metrics::new(1., cx).close().top(px(8.)).right(px(8.)))
    }
}
