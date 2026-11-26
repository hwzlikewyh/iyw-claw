use super::view::{icon, line};
use super::*;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};

#[derive(Clone)]
enum Entry {
    Item(Rc<PathBuf>, usize, usize),
    Notice(String, usize),
}
pub(super) const PANEL_HEIGHT: f32 = 256.;
fn panel(c: Colors) -> Div {
    v_flex()
        .min_h_0()
        .min_w_0()
        .w_full()
        .h(px(PANEL_HEIGHT))
        .rounded(px(8.))
        .border_1()
        .border_color(c.border)
        .overflow_hidden()
}
fn notice(label: &str, c: Colors) -> Div {
    h_flex()
        .size_full()
        .items_center()
        .justify_center()
        .text_sm()
        .text_color(c.muted_fg)
        .child(label.to_owned())
}
impl Picker {
    fn collect(&self, parent: &Path, level: usize, rows: &mut Vec<Entry>) {
        let message = match self.directories.get(parent) {
            Some(Nodes::Failed(_)) => Some("无法加载内容"),
            Some(Nodes::Ready(items)) if items.is_empty() => Some(if level == 0 {
                "这个工作区还是空的，可以直接引用整个工作区。"
            } else {
                "空文件夹"
            }),
            Some(Nodes::Ready(items)) => {
                let parent = Rc::new(parent.to_path_buf());
                for (index, item) in items.iter().enumerate() {
                    rows.push(Entry::Item(parent.clone(), index, level));
                    if self.expanded.contains(&item.path) {
                        self.collect(&item.path, level + 1, rows);
                    }
                }
                None
            }
            _ => Some("正在加载…"),
        };
        if let Some(text) = message {
            rows.push(Entry::Notice(text.into(), level));
        }
    }
    pub(super) fn tree_panel(&self, root: &Path, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut rows = Vec::new();
        self.collect(root, 0, &mut rows);
        let owner = cx.weak_entity();
        let list = uniform_list("reference-tree", rows.len(), move |indices, _, cx| {
            indices
                .map(|i| match (&rows[i], owner.upgrade()) {
                    (Entry::Item(parent, index, level), Some(view)) => view.update(cx, |s, cx| {
                        let Some(Nodes::Ready(items)) = s.directories.get(parent.as_path()) else {
                            return div().into_any_element();
                        };
                        items
                            .get(*index)
                            .map(|item| s.tree_item(item.clone(), (i, *level), cx))
                            .unwrap_or_else(|| div().into_any_element())
                    }),
                    (Entry::Notice(label, level), _) => div()
                        .h(px(24.))
                        .pl(px(8. + 24. * *level as f32))
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child(label.clone())
                        .into_any_element(),
                    _ => div().into_any_element(),
                })
                .collect::<Vec<_>>()
        })
        .size_full();
        panel(c).p(px(8.)).bg(c.muted.opacity(0.1)).child(list)
    }
    fn tree_item(
        &self,
        item: Choice,
        (i, level): (usize, usize),
        cx: &Context<Self>,
    ) -> AnyElement {
        let c = Colors::get(cx);
        let expanded = self.expanded.contains(&item.path);
        let selected = self.selection.as_ref().is_some_and(|s| s.path == item.path);
        let path = item.path.clone();
        let glyph = match (item.directory, expanded) {
            (true, true) => IconName::FolderOpen,
            (true, false) => IconName::Folder,
            _ => IconName::File,
        };
        let label = item.label.clone();
        let button = line(("reference-tree-item", i), &label, c)
            .h(px(24.))
            .min_w_0()
            .text_xs()
            .gap_1()
            .pl(px(8. + 24. * level as f32))
            .pr_2()
            .when(selected, |b| b.bg(c.muted))
            .when(item.directory, |b| {
                b.child(icon(
                    if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    },
                    px(16.),
                ))
            })
            .child(icon(glyph, px(16.)).when(item.directory, |g| g.text_color(rgb(0x3b82f6))))
            .child(div().min_w_0().flex_1().truncate().child(label.clone()))
            .tooltip(move |w, cx| {
                gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(w, cx)
            })
            .on_click(cx.listener(move |s, _, _, cx| s.pick_node(&item, cx)));
        div()
            .id(("reference-tree-row", i))
            .child(button)
            .context_menu(move |menu, _, _| {
                let path = path.clone();
                menu.item(
                    PopupMenuItem::new("在文件管理器中显示")
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                )
            })
            .into_any_element()
    }
    fn pick_node(&mut self, item: &Choice, cx: &mut Context<Self>) {
        self.selection = Some(item.clone());
        if item.directory && !self.expanded.remove(&item.path) {
            self.expanded.insert(item.path.clone());
            self.load_directory(item.path.clone(), cx);
        }
        cx.notify();
    }
    pub(super) fn artifact_panel(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let count = match &self.artifacts {
            Nodes::Loading => return panel(c).child(notice("正在加载…", c)),
            Nodes::Failed(error) => {
                return panel(c).child(
                    notice("无法加载内容", c)
                        .id("reference-artifacts-error")
                        .tooltip({
                            let error = error.clone();
                            move |w, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(error.clone())
                                    .build(w, cx)
                            }
                        }),
                )
            }
            Nodes::Ready(items) if items.is_empty() => {
                return panel(c).child(notice("当前工作区暂无可引用成果", c))
            }
            Nodes::Ready(items) => items.len(),
        };
        let owner = cx.weak_entity();
        panel(c).p_2().child(
            uniform_list("reference-artifacts", count, move |range, _, cx| {
                let Some(view) = owner.upgrade() else {
                    return vec![];
                };
                view.update(cx, |s, cx| {
                    let Nodes::Ready(rows) = &s.artifacts else {
                        return vec![];
                    };
                    range
                        .filter_map(|ix| {
                            rows.get(ix)
                                .map(|item| s.artifact_item(item.clone(), ix, cx))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .size_full(),
        )
    }
    fn artifact_item(&self, item: Choice, i: usize, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        let selected = self.selection.as_ref().is_some_and(|s| s.path == item.path);
        line(("reference-artifact", i), &item.label, c)
            .gap_2()
            .px_2()
            .py_2()
            .when(selected, |b| b.bg(c.muted))
            .child(icon(
                if item.directory {
                    IconName::Folder
                } else {
                    IconName::File
                },
                px(16.),
            ))
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(item.label.clone()),
                    )
                    .child(
                        div().truncate().text_xs().text_color(c.muted_fg).child(
                            item.conversation
                                .clone()
                                .unwrap_or_else(|| "未命名会话".into()),
                        ),
                    ),
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                s.selection = Some(item.clone());
                cx.notify();
            }))
    }
}
