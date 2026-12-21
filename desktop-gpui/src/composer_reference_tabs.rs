use super::*;
use gpui_kit::component::h_flex;
use std::collections::HashSet;

const MAX_PER_GROUP: usize = 50;
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Group {
    Bot,
    Artifact,
    Session,
    Agent,
    File,
    Knowledge,
}
const GROUPS: [Group; 6] = [
    Group::Bot,
    Group::Artifact,
    Group::Session,
    Group::Agent,
    Group::File,
    Group::Knowledge,
];

impl Group {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Bot => "Bot",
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
    tab_scroll: ScrollHandle,
    counts: [usize; 6],
    truncated: [bool; 6],
}

impl Suggestions {
    pub(super) fn filter_references(&mut self) {
        let Some(query) = &self.query else { return };
        let mut groups: [Vec<usize>; 6] = Default::default();
        let mut add = |group: Group, index: usize, text: &str| {
            let rows = &mut groups[group as usize];
            if rows.len() <= MAX_PER_GROUP
                && (group == Group::Knowledge || text.contains(&query.keyword))
            {
                rows.push(index);
            }
            rows.len() > MAX_PER_GROUP
        };
        for (i, (_, key)) in self.references.artifacts.iter().enumerate() {
            add(Group::Artifact, i, key);
        }
        let extra_offset = self.references.artifacts.len();
        for (i, (row, key)) in self.extra.iter().enumerate() {
            let group = match row {
                Candidate::Link { uri, .. } if uri.starts_with("iyw-claw://agent/") => Group::Agent,
                Candidate::Bot(..) => Group::Bot,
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
        self.references.truncated = groups.each_ref().map(|rows| rows.len() > MAX_PER_GROUP);
        self.references.counts = groups.each_ref().map(|rows| rows.len().min(MAX_PER_GROUP));
        let group = self.active_group();
        self.rows = std::mem::take(&mut groups[group as usize]);
        self.rows.truncate(MAX_PER_GROUP);
    }
    pub(super) fn show_more_hint(&self) -> bool {
        self.references.truncated[self.active_group() as usize]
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
        self.references.tab_scroll.set_offset(Point::default());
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
        self.references.tab_scroll.scroll_to_item(group as usize);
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
            let result = cx
                .background_executor()
                .spawn(async move { artifact_rows(api) })
                .await;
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
        let colors = cx.theme();
        let mut row = h_flex()
            .id("composer-reference-tabs")
            .role(Role::TabList)
            .aria_label("引用类型")
            .w_full()
            .flex_shrink_0()
            .overflow_x_scroll()
            .track_scroll(&state.tab_scroll)
            .gap_0p5()
            .p_1()
            .border_b_1()
            .border_color(colors.border);
        for group in GROUPS {
            let count = state.counts[group as usize];
            if group == Group::Knowledge && count == 0 {
                continue;
            }
            row = row.child(self.reference_tab(group, count, cx));
        }
        row
    }
    fn reference_tab(&self, group: Group, count: usize, cx: &Context<Self>) -> Button {
        let current = self.suggestions.active_group();
        let colors = cx.theme();
        let hover = colors.accent.opacity(0.5);
        let field = cx.weak_entity();
        let mut tab = Button::new(("composer-reference-tab", group as usize))
            .accessibility_label(format!("{}，{} 项", group.label(), count))
            .role(Role::Tab)
            .aria_selected(group == current)
            .focusable(false)
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .rounded_md()
            .text_xs()
            .line_height(rems(1.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.muted_foreground)
            .when(group == current, |b| {
                b.bg(colors.accent).text_color(colors.accent_foreground)
            })
            .when(group != current, |b| b.hover(move |s| s.bg(hover)))
            .child(group.label())
            .on_mouse_down(MouseButton::Left, |_, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
            })
            .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                let _ = field.update(cx, |s, cx| s.select_reference_tab(group, cx));
            })
            .on_click(cx.listener(move |s, _, _, cx| s.select_reference_tab(group, cx)));
        if count > 0 && group != Group::Knowledge {
            tab = tab.child(
                div()
                    .rounded_sm()
                    .bg(colors.muted)
                    .px_1()
                    .text_size(rems(0.7))
                    .text_color(colors.muted_foreground)
                    .child(count.to_string()),
            );
        }
        tab
    }

    fn select_reference_tab(&mut self, group: Group, cx: &mut Context<Self>) {
        self.suggestions.pin_group(group);
        cx.notify();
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
            Group::File => menu.files.loading(),
            Group::Artifact => menu.references.pending.is_some(),
            _ => false,
        };
        div()
            .px_2()
            .py_3()
            .text_color(cx.theme().muted_foreground)
            .child(if loading {
                "搜索中…"
            } else {
                "无匹配项"
            })
            .into_any_element()
    }
}

fn artifact_rows(api: Service) -> Result<Vec<(Candidate, String)>, String> {
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    let mut page = 1;
    loop {
        let (pages, items) = crate::project_reference::artifact_page(&api, None, page)?;
        for item in items {
            if !seen.insert(item.path.clone()) {
                continue;
            }
            let key = format!(
                "{} {} {}",
                item.label,
                item.path.display(),
                item.conversation.as_deref().unwrap_or("")
            )
            .to_lowercase();
            rows.push((Candidate::Artifact(item), key));
        }
        if page >= pages {
            return Ok(rows);
        }
        page += 1;
    }
}
