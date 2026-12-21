use super::*;
use crate::composer_source_menu::{self, Choice, Kind, Scope};
use crate::service::Service;
use gpui_kit::{base::Button, component::v_flex};
use std::{ops::Range, time::Instant};

const CACHE_AGE: Duration = Duration::from_secs(60);
#[path = "composer_suggestion_view.rs"]
mod view;
#[path = "composer_suggestion_keys.rs"]
mod keys;
#[path = "composer_references.rs"]
mod references;
use references::Candidate;
#[path = "composer_reference_files.rs"]
mod reference_files;
use reference_files::FileSearch;
#[path = "composer_reference_tabs.rs"]
mod reference_tabs;
use reference_tabs::References;

#[derive(PartialEq)]
pub(super) struct Query {
    trigger: char,
    range: Range<usize>,
    keyword: String,
}

impl Query {
    fn read(field: &TextareaState) -> Option<Self> {
        let caret = field.selected_range();
        if !caret.is_empty() {
            return None;
        }
        let content = field.content();
        let before = content.text().get(..caret.start)?;
        let boundary = before
            .rfind(char::is_whitespace)
            .map_or(0, |i| i + before[i..].chars().next().unwrap().len_utf8());
        let trigger = before[boundary..].chars().next()?;
        if !matches!(trigger, '#' | '$' | '@' | '/') {
            return None;
        }
        let start = boundary;
        if before[..start]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace())
            || content
                .tokens()
                .iter()
                .any(|t| t.range().end > start && t.range().start < caret.end)
        {
            return None;
        }
        let keyword = &before[start + 1..];
        if matches!(trigger, '#' | '$')
            && keyword
                .chars()
                .any(|c| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.')))
        {
            return None;
        }
        Some(Self {
            trigger,
            range: start..caret.end,
            keyword: keyword.to_lowercase(),
        })
    }
}

pub(super) struct Suggestions {
    pub(super) scope: Scope,
    pub(super) api: Option<Service>,
    pub(super) query: Option<Query>,
    choices: Vec<(Candidate, String)>,
    extra: Vec<(Candidate, String)>,
    files: FileSearch,
    references: References,
    rows: Vec<usize>,
    selected: usize,
    updated: Option<Instant>,
    pub(super) loading: bool,
    error: bool,
    scroll: UniformListScrollHandle,
}

impl Suggestions {
    pub(super) fn new(scope: Scope, api: Option<Service>) -> Self {
        Self {
            scope,
            api,
            query: None,
            choices: Vec::new(),
            extra: Vec::new(),
            files: FileSearch::default(),
            references: References::default(),
            rows: Vec::new(),
            selected: 0,
            loading: false,
            error: false,
            updated: None,
            scroll: Default::default(),
        }
    }
    fn filter(&mut self) {
        self.rows.clear();
        if self.query.as_ref().is_some_and(|q| q.trigger == '@') {
            self.filter_references();
        } else if let Some(query) = &self.query {
            let choices = if matches!(query.trigger, '#' | '$') {
                &self.choices
            } else {
                &self.extra
            };
            self.rows.extend(
                choices
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, search))| search.contains(&query.keyword))
                    .map(|(i, _)| i),
            );
        }
        self.selected = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
    fn candidate(&self, trigger: char, index: usize) -> Option<&Candidate> {
        if matches!(trigger, '#' | '$') {
            return self.choices.get(index).map(|c| &c.0);
        }
        let index = if trigger == '@' {
            if let Some((choice, _)) = self.references.artifacts.get(index) {
                return Some(choice);
            }
            index.checked_sub(self.references.artifacts.len())?
        } else {
            index
        };
        self.extra
            .get(index)
            .map(|c| &c.0)
            .or_else(|| self.files.get(index.checked_sub(self.extra.len())?))
    }
    pub(super) fn file_loading(&self) -> bool {
        self.files.loading() || self.references.pending.is_some()
    }
    pub(super) fn dismiss(&mut self) {
        self.query = None;
        self.reset_group();
        self.files.stop_deep();
    }
}

impl ComposerField {
    pub(super) fn update_suggestions(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let query = Query::read(self.input.read(cx))
            .filter(|q| q.trigger != '$' || self.suggestions.scope.agent == "codex");
        if self.suggestions.query.is_none() && query.is_some() {
            self.suggestions.error = false;
        }
        if self.suggestions.query != query {
            let trigger = query.as_ref().map(|q| q.trigger);
            if self.suggestions.query.as_ref().map(|q| q.trigger) != trigger {
                self.suggestions.reset_group();
            }
            self.suggestions.query = query;
            if let Some(trigger @ ('@' | '/')) = trigger {
                self.load_references(trigger, cx);
            }
            if trigger == Some('@') {
                self.load_files(cx);
                self.fetch_reference_artifacts(cx);
            } else {
                self.suggestions.files.stop_deep();
            }
            self.suggestions.filter();
        }
        if !self.suggestions.loading
            && !self.suggestions.error
            && self
                .suggestions
                .updated
                .is_none_or(|at| at.elapsed() >= CACHE_AGE)
        {
            self.fetch_skills(cx);
        }
        cx.notify();
    }
    pub(super) fn fetch_skills(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.suggestions.api.clone() else {
            return;
        };
        let scope = self.suggestions.scope.clone();
        if scope.agent.is_empty() {
            return;
        }
        self.suggestions.loading = true;
        let request = scope.clone();
        let result = cx.background_executor().spawn(async move {
            composer_source_menu::fetch(&api, (Kind::Skill, &request.agent, request.path)).map(
                |choices| {
                    choices
                        .into_iter()
                        .map(|choice| {
                            let search =
                                format!("{} {}", choice.label(), choice.slug()).to_lowercase();
                            (Candidate::Skill(choice), search)
                        })
                        .collect()
                },
            )
        });
        cx.spawn(async move |view, cx| {
            let result = result.await;
            let _ = view.update(cx, |field, cx| {
                let menu = &mut field.suggestions;
                if menu.scope != scope {
                    return;
                }
                menu.loading = false;
                menu.error = result.is_err();
                if let Ok(choices) = result {
                    menu.updated = Some(Instant::now());
                    menu.choices = choices;
                    if menu
                        .query
                        .as_ref()
                        .is_some_and(|q| matches!(q.trigger, '#' | '$'))
                    {
                        menu.filter();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn choose_skill(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        let Some(query) = self.suggestions.query.take() else {
            return;
        };
        self.suggestions.files.stop_deep();
        if Query::read(self.input.read(cx)).as_ref() != Some(&query) {
            cx.notify();
            return;
        }
        let Some(&slot) = self.suggestions.rows.get(index) else {
            return;
        };
        let Some(choice) = self.suggestions.candidate(query.trigger, slot).cloned() else {
            return;
        };
        let scope = &self.suggestions.scope;
        let _ = self.owner.update(cx, |s, cx| {
            if Scope::of(s) != *scope {
                return;
            }
            s.draft.update(cx, |input, cx| {
                input.set_selected_range(query.range, cx);
                input.replace("", w, cx);
            });
            if let Err(error) = choice.apply(s, w, cx) {
                s.status = error;
            }
            cx.notify();
        });
        cx.notify();
    }
}
