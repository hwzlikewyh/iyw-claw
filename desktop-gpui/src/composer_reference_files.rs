use super::{Candidate, ComposerField, CACHE_AGE};
use crate::service::Service;
use gpui_kit::{BackgroundExecutor, Context, Task};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::Deserialize;
use serde_json::json;
use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::Instant,
};

const SEARCH_DEPTH: usize = 10;
const DIRECTORY_CONCURRENCY: usize = 4;
type Rows = Vec<(Candidate, String)>;

#[derive(Clone, Default)]
struct Directory {
    relative: PathBuf,
    rules: Vec<Arc<Gitignore>>,
}

#[derive(Default)]
struct Contents {
    rows: Rows,
    directories: Vec<Directory>,
}

#[derive(Default)]
pub(super) struct FileSearch {
    generation: String,
    deep_generation: String,
    first: Contents,
    rest: Option<Rows>,
    loaded: Option<Instant>,
    root_task: Option<Task<()>>,
    deep_task: Option<Task<()>>,
    pub(super) error: bool,
}

impl FileSearch {
    pub(super) fn rows(&self, deep: bool) -> impl Iterator<Item = &(Candidate, String)> {
        self.first
            .rows
            .iter()
            .chain(self.rest.iter().filter(move |_| deep).flatten())
    }

    pub(super) fn get(&self, index: usize) -> Option<&Candidate> {
        let row = self.first.rows.get(index).or_else(|| {
            self.rest
                .as_ref()?
                .get(index.checked_sub(self.first.rows.len())?)
        })?;
        Some(&row.0)
    }

    pub(super) fn loading(&self) -> bool {
        self.root_task.is_some() || self.deep_task.is_some()
    }

    pub(super) fn stop_deep(&mut self) {
        self.deep_task.take();
        self.deep_generation = uuid::Uuid::new_v4().to_string();
    }
}

impl ComposerField {
    pub(super) fn load_files(&mut self, cx: &mut Context<Self>) {
        let menu = &mut self.suggestions;
        let deep = menu
            .query
            .as_ref()
            .is_some_and(|q| q.trigger == '@' && !q.keyword.is_empty());
        if !deep {
            menu.files.stop_deep();
        }
        let Some(root) = menu.scope.path.as_ref().map(PathBuf::from) else {
            return;
        };
        let Some(api) = menu.api.clone() else { return };
        if menu
            .files
            .loaded
            .is_some_and(|at| at.elapsed() >= CACHE_AGE)
        {
            menu.files = FileSearch::default();
        }
        if menu.files.root_task.is_some() {
            return;
        }
        if menu.files.loaded.is_none() {
            menu.files.generation = uuid::Uuid::new_v4().to_string();
            self.load_file_root(api, root, cx);
        } else if deep && menu.files.rest.is_none() && menu.files.deep_task.is_none() {
            self.load_file_descendants(api, root, cx);
        }
    }

    fn load_file_root(&mut self, api: Service, root: PathBuf, cx: &mut Context<Self>) {
        let (scope, generation) = (
            self.suggestions.scope.clone(),
            self.suggestions.files.generation.clone(),
        );
        let request = cx
            .background_executor()
            .spawn(async move { read_directory(&api, &root, Directory::default()) });
        self.suggestions.files.error = false;
        self.suggestions.files.root_task = Some(cx.spawn(async move |owner, cx| {
            let result = request.await;
            let _ = owner.update(cx, |s, cx| {
                let files = &mut s.suggestions.files;
                if files.generation != generation || s.suggestions.scope != scope {
                    return;
                }
                files.root_task.take();
                files.error = result.is_err();
                if let Ok(first) = result {
                    files.first = first;
                    files.loaded = Some(Instant::now());
                    s.load_files(cx);
                }
                if s.suggestions
                    .query
                    .as_ref()
                    .is_some_and(|q| q.trigger == '@')
                {
                    s.suggestions.filter();
                }
                cx.notify();
            });
        }));
    }

    fn load_file_descendants(&mut self, api: Service, root: PathBuf, cx: &mut Context<Self>) {
        let files = &mut self.suggestions.files;
        let initial = files.first.directories.clone();
        files.deep_generation = uuid::Uuid::new_v4().to_string();
        let (scope, generation) = (self.suggestions.scope.clone(), files.generation.clone());
        let deep_generation = files.deep_generation.clone();
        let executor = cx.background_executor().clone();
        files.error = false;
        files.deep_task = Some(cx.spawn(async move |owner, cx| {
            let result = descendants(api, root, initial, &executor).await;
            let _ = owner.update(cx, |s, cx| {
                let files = &mut s.suggestions.files;
                if files.generation != generation
                    || files.deep_generation != deep_generation
                    || s.suggestions.scope != scope
                {
                    return;
                }
                files.deep_task.take();
                files.error = result.is_err();
                files.rest = result.ok();
                s.suggestions.filter();
                cx.notify();
            });
        }));
    }
}

async fn descendants(
    api: Service,
    root: PathBuf,
    mut level: Vec<Directory>,
    executor: &BackgroundExecutor,
) -> Result<Rows, String> {
    let mut rows = Rows::new();
    for _ in 1..SEARCH_DEPTH {
        if level.is_empty() {
            break;
        }
        let mut next = Vec::new();
        for batch in level.chunks(DIRECTORY_CONCURRENCY) {
            let tasks: Vec<_> = batch
                .iter()
                .cloned()
                .map(|dir| {
                    let (api, root) = (api.clone(), root.clone());
                    executor.spawn(async move { read_directory(&api, &root, dir) })
                })
                .collect();
            for task in tasks {
                let result = task.await?;
                rows.extend(result.rows);
                next.extend(result.directories);
            }
        }
        level = next;
    }
    Ok(rows)
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    path: PathBuf,
    kind: String,
}

fn read_directory(api: &Service, root: &Path, mut dir: Directory) -> Result<Contents, String> {
    let path = root.join(&dir.relative);
    let entries: Vec<Entry> = api.call("get_file_tree", json!({"path": path, "maxDepth": 1}))?;
    if entries
        .iter()
        .any(|e| e.name == ".gitignore" && e.kind == "file")
    {
        if let Some(rules) = read_rules(api, root, &dir.relative) {
            dir.rules.push(Arc::new(rules));
        }
    }
    let mut result = Contents::default();
    for entry in entries {
        let mut parts = entry.path.components();
        if entry.name == ".gitignore"
            || !matches!(parts.next(), Some(Component::Normal(_)))
            || parts.next().is_some()
        {
            continue;
        }
        let relative = dir.relative.join(entry.path);
        let target = root.join(&relative);
        let directory = entry.kind == "dir";
        if dir
            .rules
            .iter()
            .any(|r| r.matched(&target, directory).is_ignore())
        {
            continue;
        }
        let label = relative.to_string_lossy().replace('\\', "/");
        let search = label.to_lowercase();
        result
            .rows
            .push((Candidate::File(label, directory), search));
        if directory {
            result.directories.push(Directory {
                relative,
                rules: dir.rules.clone(),
            });
        }
    }
    Ok(result)
}

fn read_rules(api: &Service, root: &Path, relative: &Path) -> Option<Gitignore> {
    #[derive(Deserialize)]
    struct Preview {
        content: String,
    }
    let preview: Preview = api
        .call(
            "read_file_preview",
            json!({
                "rootPath": root, "path": relative.join(".gitignore")
            }),
        )
        .ok()?;
    let mut builder = GitignoreBuilder::new(root.join(relative));
    builder.case_insensitive(true).ok()?;
    for line in preview.content.lines() {
        let _ = builder.add_line(None, line);
    }
    builder.build().ok()
}
