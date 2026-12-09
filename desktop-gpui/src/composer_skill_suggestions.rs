use super::*;
use crate::composer_source_menu::{self, Choice, Kind, Scope};
use crate::service::Service;
use gpui_kit::{base::Button, component::v_flex};
use std::{ops::Range, time::Instant};

const CACHE_AGE: Duration = Duration::from_secs(60);
const ROW: f32 = 32.;
const VISIBLE: usize = 6;
#[path = "composer_references.rs"]
mod references;
use references::Candidate;

#[derive(PartialEq)]
pub(super) struct Query {
    trigger: char,
    range: Range<usize>,
    keyword: String,
}

impl Query {
    fn read(field: &TextareaState) -> Option<Self> {
        let caret = field.selected_range();
        if !caret.is_empty() { return None; }
        let content = field.content();
        let before = content.text().get(..caret.start)?;
        let boundary = before.rfind(char::is_whitespace).map_or(0, |i| i + before[i..].chars().next().unwrap().len_utf8());
        let trigger = before[boundary..].chars().next()?;
        if !matches!(trigger, '#' | '$' | '@' | '/') { return None; }
        let start = boundary;
        if before[..start].chars().next_back().is_some_and(|c| !c.is_whitespace())
            || content.tokens().iter().any(|t| t.range().end > start && t.range().start < caret.end) {
            return None;
        }
        let keyword = &before[start + 1..];
        if matches!(trigger, '#' | '$') && keyword.chars().any(|c| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))) {
            return None;
        }
        Some(Self { trigger, range: start..caret.end, keyword: keyword.to_lowercase() })
    }
}

pub(super) struct Suggestions {
    pub(super) scope: Scope,
    pub(super) api: Option<Service>,
    pub(super) query: Option<Query>,
    choices: Vec<(Candidate, String)>,
    extra: Vec<(Candidate, String)>,
    files: Vec<(Candidate, String)>,
    file_time: Option<Instant>,
    pub(super) file_loading: bool,
    rows: Vec<usize>,
    selected: usize,
    updated: Option<Instant>,
    pub(super) loading: bool,
    error: bool,
    scroll: UniformListScrollHandle,
}

impl Suggestions {
    pub(super) fn new(scope: Scope, api: Option<Service>) -> Self {
        Self { scope, api, query: None, choices: Vec::new(), extra: Vec::new(), files: Vec::new(),
            file_time: None, file_loading: false, rows: Vec::new(),
            selected: 0, loading: false, error: false, updated: None, scroll: Default::default() }
    }
    fn filter(&mut self) {
        self.rows.clear();
        if let Some(query) = &self.query {
            let choices = if matches!(query.trigger, '#' | '$') { &self.choices } else { &self.extra };
            self.rows.extend(choices.iter().enumerate()
                .filter(|(_, (_, search))| search.contains(&query.keyword)).map(|(i, _)| i));
            if query.trigger == '@' {
                self.rows.extend(self.files.iter().enumerate().filter(|(_,(_,key))|key.contains(&query.keyword))
                    .take(50).map(|(i,_)| choices.len()+i));
            }
        }
        self.selected = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
    fn candidate(&self, trigger: char, index: usize) -> Option<&Candidate> {
        if matches!(trigger, '#' | '$') { return self.choices.get(index).map(|c| &c.0); }
        self.extra.get(index).or_else(|| self.files.get(index.checked_sub(self.extra.len())?)).map(|c| &c.0)
    }
}

impl ComposerField {
    pub(super) fn update_suggestions(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let query = Query::read(self.input.read(cx)).filter(|q| q.trigger != '$' || self.suggestions.scope.agent == "codex");
        if let Some(q) = &query {
            if matches!(q.trigger, '@' | '/') && self.suggestions.query != query {
                self.load_references(q.trigger, cx);
            }
        }
        if self.suggestions.query.is_none() && query.is_some() {
            self.suggestions.error = false;
        }
        if self.suggestions.query != query {
            self.suggestions.query = query;
            self.suggestions.filter();
        }
        if !self.suggestions.loading && !self.suggestions.error &&
            self.suggestions.updated.is_none_or(|at| at.elapsed() >= CACHE_AGE) {
            self.fetch_skills(cx);
        }
        cx.notify();
    }
    pub(super) fn fetch_skills(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.suggestions.api.clone() else { return };
        let scope = self.suggestions.scope.clone();
        if scope.agent.is_empty() { return; }
        self.suggestions.loading = true;
        let request = scope.clone();
        let result = cx.background_executor().spawn(async move {
            composer_source_menu::fetch(&api, (Kind::Skill, &request.agent, request.path))
                .map(|choices| choices.into_iter().map(|choice| {
                    let search = format!("{} {}", choice.label(), choice.slug()).to_lowercase();
                    (Candidate::Skill(choice), search)
                }).collect())
        });
        cx.spawn(async move |view, cx| {
            let result = result.await;
            let _ = view.update(cx, |field, cx| {
                let menu = &mut field.suggestions;
                if menu.scope != scope { return; }
                menu.loading = false;
                menu.error = result.is_err();
                if let Ok(choices) = result {
                    menu.updated = Some(Instant::now());
                    menu.choices = choices;
                    menu.filter();
                }
                cx.notify();
            });
        }).detach();
    }
    fn choose_skill(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(query) = self.suggestions.query.take() else { return };
        if Query::read(self.input.read(cx)).as_ref() != Some(&query) { cx.notify(); return; }
        let Some(&slot) = self.suggestions.rows.get(index) else { return };
        let Some(choice) = self.suggestions.candidate(query.trigger, slot).cloned() else { return };
        let scope = &self.suggestions.scope;
        let _ = self.owner.update(cx, |s, cx| {
            if Scope::of(s) != *scope { return; }
            s.draft.update(cx, |input, cx| {
                input.set_selected_range(query.range, cx);
                input.replace("", w, cx);
            });
            if let Err(error) = choice.apply(s, w, cx) { s.status = error; }
            cx.notify();
        });
        cx.notify();
    }
    pub(super) fn skill_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.suggestions.query.is_none() || self.input.update(cx, |i, cx| i.marked_text_range(w, cx).is_some()) {
            cx.propagate();
            return;
        }
        let menu = &mut self.suggestions;
        if Query::read(self.input.read(cx)) != menu.query {
            menu.query = None;
            cx.notify();
            cx.propagate();
            return;
        }
        match key {
            "escape" => menu.query = None,
            "up" | "down" if !menu.rows.is_empty() => {
                let count = menu.rows.len();
                menu.selected = (menu.selected + if key == "up" { count - 1 } else { 1 }) % count;
                menu.scroll.scroll_to_item(menu.selected, ScrollStrategy::Nearest);
            }
            "enter" | "tab" if !menu.rows.is_empty() => {
                let index = menu.selected;
                self.choose_skill(index, w, cx);
            }
            "enter" if menu.query.as_ref().is_some_and(|q|
                (matches!(q.trigger, '#' | '$') && menu.loading) || (q.trigger == '@' && menu.file_loading)) => {}
            _ => { cx.propagate(); return; }
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }
    pub(super) fn suggestion_menu(&self, w: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let menu = &self.suggestions;
        let trigger = menu.query.as_ref()?.trigger;
        if trigger == '/' && menu.rows.is_empty() { return None; }
        if !self.input.read(cx).focus_handle(cx).is_focused(w) { return None; }
        let colors = crate::appearance::Colors::get(cx);
        let mut list = v_flex().occlude().p_1().rounded_lg().border_1().border_color(colors.border)
            .bg(colors.panel).text_color(colors.foreground).text_sm().shadow_md()
            .w(px(300.).min(w.viewport_size().width - px(12.)));
        if menu.rows.is_empty() {
            list = if trigger == '@' {
                list.child(div().px_2().py_1().child(if menu.file_loading { "正在读取项目文件…" } else { "没有匹配的引用" }))
            } else if menu.error {
                list.child(Button::new("retry-hash-skills").child("重试加载技能")
                    .on_click(cx.listener(|s, _, _, cx| { if !s.suggestions.loading { s.fetch_skills(cx); } })))
            } else { list.child(div().px_2().py_1().child(if menu.loading { "正在加载技能…" } else { "没有匹配的技能" })) };
        } else {
            let owner = cx.weak_entity();
            list = list.child(uniform_list("hash-skill-list", menu.rows.len(), move |range, _, cx| {
                let Some(field) = owner.upgrade() else { return Vec::new() };
                field.update(cx, |s, cx| range.filter_map(|i| {
                    let trigger = s.suggestions.query.as_ref()?.trigger;
                    let choice = s.suggestions.candidate(trigger, *s.suggestions.rows.get(i)?)?;
                    Some(Button::new(("hash-skill", i)).accessibility_label(choice.label().to_owned())
                        .w_full().h(px(ROW)).flex().items_center().px_2().rounded_md()
                        .when(i == s.suggestions.selected, |b| b.bg(colors.muted))
                        .hover(move |b| b.bg(colors.muted)).child(div().truncate().child(choice.label().to_owned()))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |s, _, w, cx| {
                            w.prevent_default(); s.choose_skill(i, w, cx); cx.stop_propagation();
                        })))
                }).collect())
            }).track_scroll(&menu.scroll).h(px(menu.rows.len().min(VISIBLE) as f32 * ROW)));
        }
        let caret = self.input.read(cx).input_bounds();
        Some(deferred(anchored().anchor(Anchor::BottomLeft).position(caret.origin)
            .snap_to_window_with_margin(Edges::all(px(4.))).child(list)).with_priority(102).into_any_element())
    }
}
