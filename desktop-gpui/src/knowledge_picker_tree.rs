use super::*;
use crate::appearance::Colors;
use gpui_kit::base::Button;

#[derive(Clone)]
pub(super) enum RowKind {
    Choice {
        item: Choice,
        checked: bool,
        partial: bool,
        disabled: bool,
        open: Option<bool>,
        status: String,
        automatic: bool,
    },
    Load {
        id: String,
        label: String,
        enabled: bool,
    },
    Notice(String),
}
#[derive(Clone)]
pub(super) struct Row {
    pub level: usize,
    pub kind: RowKind,
}

impl Picker {
    pub(super) fn collect(
        &self,
        folder: &Folder,
        (level, inherited, query): (usize, bool, &str),
        rows: &mut Vec<Row>,
    ) {
        let item = folder.choice(self.category);
        let chosen = self.chosen(&item);
        let partial = self.selection.as_ref().is_some_and(|s| {
            s.selected
                .iter()
                .any(|c| c.category == self.category && folder.contains(&c.folder_id))
        });
        let automatic = !query.is_empty() && folder.children.iter().any(|c| c.matches(query));
        let open = automatic
            || self
                .expanded
                .contains(&(self.category, folder.folder_id.clone()));
        rows.push(Row {
            level,
            kind: RowKind::Choice {
                item,
                checked: chosen || inherited,
                partial,
                disabled: inherited,
                open: Some(open),
                status: folder.file_count.to_string(),
                automatic,
            },
        });
        if !open {
            return;
        }
        for child in folder.children.iter().filter(|c| c.matches(query)) {
            self.collect(child, (level + 1, inherited || chosen, query), rows);
        }
        self.collect_files(folder, (level + 1, inherited || chosen), rows);
    }

    fn collect_files(
        &self,
        folder: &Folder,
        (level, inherited): (usize, bool),
        rows: &mut Vec<Row>,
    ) {
        let id = folder.folder_id.clone();
        let Some(files) = self.files.get(&(self.category, id.clone())) else {
            rows.push(Row {
                level,
                kind: RowKind::Load {
                    id,
                    label: "正在加载…".into(),
                    enabled: false,
                },
            });
            return;
        };
        for file in &files.items {
            let item = file.choice(self.category);
            let ready = file.doc_id.as_ref().is_some_and(|s| !s.is_empty());
            let checked = self.chosen(&item) || (inherited && ready);
            rows.push(Row {
                level,
                kind: RowKind::Choice {
                    item,
                    checked,
                    partial: false,
                    disabled: inherited || !ready,
                    open: None,
                    automatic: false,
                    status: if ready {
                        String::new()
                    } else {
                        "暂不可检索".into()
                    },
                },
            });
        }
        self.file_status(folder, (level, files), rows);
    }

    fn file_status(&self, folder: &Folder, (level, files): (usize, &Files), rows: &mut Vec<Row>) {
        let id = folder.folder_id.clone();
        if let Some(error) = &files.error {
            rows.push(Row {
                level,
                kind: RowKind::Notice(error.clone()),
            });
            rows.push(Row {
                level,
                kind: RowKind::Load {
                    id,
                    label: "重新加载".into(),
                    enabled: true,
                },
            });
        } else if files.busy || files.items.len() < files.total {
            let label = if files.busy {
                "正在加载…".into()
            } else {
                format!("加载更多（已显示 {} / {}）", files.items.len(), files.total)
            };
            rows.push(Row {
                level,
                kind: RowKind::Load {
                    id,
                    label,
                    enabled: !files.busy,
                },
            });
        } else if files.items.is_empty() && folder.children.is_empty() {
            rows.push(Row {
                level,
                kind: RowKind::Notice("文件夹为空".into()),
            });
        }
    }

    pub(super) fn tree(&self, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        match &self.folders[self.category as usize] {
            None => return self.notice("正在加载…", false, cx),
            Some(Err(error)) => return self.notice(error, true, cx),
            Some(Ok(folders)) if self.rows.is_empty() => {
                return self.notice(
                    if folders.is_empty() {
                        "当前库暂无文件夹"
                    } else {
                        "没有匹配的文件夹"
                    },
                    false,
                    cx,
                )
            }
            _ => {}
        }
        let rows = self.rows.clone();
        let owner = cx.weak_entity();
        uniform_list("knowledge-tree", rows.len(), move |indices, _, cx| {
            indices
                .map(|i| {
                    owner
                        .update(cx, |s, cx| s.tree_row((i, &rows[i]), cx))
                        .unwrap_or_else(|_| div().into_any_element())
                })
                .collect::<Vec<_>>()
        })
        .size_full()
        .text_color(c.foreground)
        .into_any_element()
    }

    fn tree_row(&self, (index, row): (usize, &Row), cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        let left = 28. * row.level as f32;
        match &row.kind {
            RowKind::Choice { .. } => self.choice_row((index, row), cx).into_any_element(),
            RowKind::Notice(label) => div()
                .h(px(40.))
                .pl(px(left + 12.))
                .pr_3()
                .flex()
                .items_center()
                .text_xs()
                .text_color(c.muted_fg)
                .child(div().truncate().child(label.clone()))
                .into_any_element(),
            RowKind::Load { id, label, enabled } => {
                let id = id.clone();
                div()
                    .h(px(40.))
                    .pl(px(left + 12.))
                    .child(
                        Button::new(("knowledge-load-files", index))
                            .h_full()
                            .px_2()
                            .text_sm()
                            .rounded(px(4.))
                            .disabled(!enabled || self.saving)
                            .accessibility_label(label.clone())
                            .child(label.clone())
                            .hover(move |s| s.bg(c.muted))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.load_files(id.clone(), cx);
                                s.refresh_rows(cx);
                            })),
                    )
                    .into_any_element()
            }
        }
    }

}
