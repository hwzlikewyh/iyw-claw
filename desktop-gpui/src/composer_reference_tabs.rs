use super::*;
use gpui_kit::component::h_flex;
use std::collections::HashSet;

const MAX_PER_GROUP: usize = 50;
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Group {
    Artifact,
    Session,
    Agent,
    File,
    Knowledge,
}
const GROUPS: [Group; 5] = [
    Group::Artifact,
    Group::Session,
    Group::Agent,
    Group::File,
    Group::Knowledge,
];

impl Group {
    fn label(self) -> &'static str {
        match self {
            Self::Artifact => "成果",
            Self::Session => "会话",
            Self::Agent => "智能体",
            Self::File => "文件",
            Self::Knowledge => "知识库",
        }
    }
}

#[derive(Default)]
pub(super) struct References {
    pub(super) artifacts: Vec<(Candidate, String)>,
    generation: String,
    updated: Option<Instant>,
    pub(super) pending: Option<Task<()>>,
    failed: bool,
    pinned: Option<Group>,
    counts: [usize; 5],
}

impl Suggestions {
    pub(super) fn filter_references(&mut self) {
        let Some(query) = &self.query else { return };
        let mut groups: [Vec<usize>; 5] = Default::default();
        let mut add = |group: Group, index: usize, text: &str| {
            let rows = &mut groups[group as usize];
            if rows.len() < MAX_PER_GROUP
                && (group == Group::Knowledge || text.contains(&query.keyword))
            {
                rows.push(index);
            }
            rows.len() >= MAX_PER_GROUP
        };
        for (i, (_, key)) in self.references.artifacts.iter().enumerate() {
            add(Group::Artifact, i, key);
        }
        let extra_offset = self.references.artifacts.len();
        for (i, (row, key)) in self.extra.iter().enumerate() {
            let group = match row {
                Candidate::Link(_, uri) if uri.starts_with("iyw-claw://agent/") => Group::Agent,
                Candidate::Knowledge => Group::Knowledge,
                _ => Group::Session,
            };
            add(group, extra_offset + i, key);
        }
        let files_offset = extra_offset + self.extra.len();
        for (i, (_, key)) in self.files.rows(!query.keyword.is_empty()).enumerate() {
            if add(Group::File, files_offset + i, key) {
                break;
            }
        }
        self.references.counts = groups.each_ref().map(Vec::len);
        let group = self.active_group();
        self.rows = std::mem::take(&mut groups[group as usize]);
    }
    pub(super) fn active_group(&self) -> Group {
        self.references.pinned.unwrap_or_else(|| {
            GROUPS
                .iter()
                .copied()
                .find(|g| *g != Group::Knowledge && self.references.counts[*g as usize] > 0)
                .unwrap_or(Group::Artifact)
        })
    }
    pub(super) fn reset_group(&mut self) {
        self.references.pinned = None;
    }
    pub(super) fn cycle_group(&mut self, forward: bool) {
        let count = if self.references.counts[Group::Knowledge as usize] > 0 {
            GROUPS.len()
        } else {
            GROUPS.len() - 1
        };
        let delta = if forward { 1 } else { count - 1 };
        self.pin_group(GROUPS[(self.active_group() as usize + delta) % count]);
    }
    fn pin_group(&mut self, group: Group) {
        self.references.pinned = Some(group);
        self.filter();
    }
}

impl ComposerField {
    pub(super) fn fetch_reference_artifacts(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.suggestions.references;
        if state.pending.is_some() || state.updated.is_some_and(|at| at.elapsed() < CACHE_AGE) {
            return;
        }
        let Some(api) = self.suggestions.api.clone() else {
            return;
        };
        let scope = self.suggestions.scope.clone();
        let generation = uuid::Uuid::new_v4().to_string();
        state.generation = generation.clone();
        state.failed = false;
        state.pending = Some(cx.spawn(async move |owner, cx| {
            let mut page = 1;
            let mut seen = HashSet::new();
            let mut rows = Vec::new();
            let result = loop {
                let api = api.clone();
                match cx
                    .background_executor()
                    .spawn(async move { crate::project_reference::artifact_page(&api, None, page) })
                    .await
                {
                    Ok((pages, items)) => {
                        for item in items {
                            if seen.insert(item.path.clone()) {
                                let key = format!(
                                    "{} {} {}",
                                    item.label,
                                    item.path.display(),
                                    item.conversation.as_deref().unwrap_or("")
                                )
                                .to_lowercase();
                                rows.push((Candidate::Artifact(item), key));
                            }
                        }
                        if page >= pages {
                            break Ok(rows);
                        }
                        page += 1;
                    }
                    Err(e) => break Err(e),
                }
            };
            let _ = owner.update(cx, |s, cx| {
                let state = &mut s.suggestions.references;
                if state.generation != generation || s.suggestions.scope != scope {
                    return;
                }
                state.pending.take();
                state.failed = result.is_err();
                if let Ok(rows) = result {
                    state.artifacts = rows;
                    state.updated = Some(Instant::now());
                }
                if s.suggestions
                    .query
                    .as_ref()
                    .is_some_and(|q| q.trigger == '@')
                {
                    s.suggestions.filter();
                    cx.notify();
                }
            });
        }));
    }
    pub(super) fn reference_tabs(&self, cx: &Context<Self>) -> impl IntoElement {
        let state = &self.suggestions.references;
        let current = self.suggestions.active_group();
        let colors = crate::appearance::Colors::get(cx);
        let mut row = h_flex()
            .gap_0p5()
            .pb_1()
            .border_b_1()
            .border_color(colors.border);
        for group in GROUPS {
            let count = state.counts[group as usize];
            let mut tab = Button::new(("composer-reference-tab", group as usize))
                .accessibility_label(format!("{}，{} 项", group.label(), count))
                .role(Role::Tab)
                .aria_selected(group == current)
                .tab_stop(false)
                .px_2()
                .py_1()
                .rounded_md()
                .text_xs()
                .when(group == current, |b| b.bg(colors.muted))
                .child(group.label())
                .on_mouse_down(MouseButton::Left, |_, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.suggestions.pin_group(group);
                    cx.notify();
                }));
            if count > 0 && group != Group::Knowledge {
                tab = tab.child(div().text_xs().child(count.to_string()));
            }
            if count == MAX_PER_GROUP {
                tab = tab.tooltip(|w, cx| {
                    gpui_kit::component::tooltip::Tooltip::new("显示前 50 条").build(w, cx)
                });
            }
            row = row.child(tab);
        }
        div()
            .id("composer-reference-tabs")
            .role(Role::TabList)
            .aria_label("引用类型")
            .child(row)
    }
    pub(super) fn reference_empty(&self, cx: &Context<Self>) -> AnyElement {
        let menu = &self.suggestions;
        let group = menu.active_group();
        let failed = (menu.files.error && group == Group::File)
            || (menu.references.failed && group == Group::Artifact);
        if failed {
            return Button::new("retry-references")
                .child("重新加载")
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        w.prevent_default();
                        if group == Group::File {
                            s.load_files(cx)
                        } else {
                            s.fetch_reference_artifacts(cx)
                        }
                    }),
                )
                .into_any_element();
        }
        let loading = match group {
            Group::File => menu.file_loading(),
            Group::Artifact => menu.references.pending.is_some(),
            _ => false,
        };
        div()
            .px_2()
            .py_1()
            .child(if loading {
                "正在加载引用…"
            } else {
                "没有匹配的引用"
            })
            .into_any_element()
    }
}
