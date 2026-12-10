use super::*;
use crate::search::Artifact;
use serde_json::json;
use std::path::Component;

#[derive(Clone)]
pub(crate) struct Choice {
    pub path: PathBuf,
    pub label: String,
    pub directory: bool,
    pub conversation: Option<String>,
}
impl Choice {
    pub(super) fn directory(path: PathBuf) -> Self {
        let label = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        Self {
            path,
            label,
            directory: true,
            conversation: None,
        }
    }
    pub(crate) fn attachment(&self) -> Attachment {
        let path = self.path.to_string_lossy().into_owned();
        Attachment {
            id: uuid::Uuid::new_v4().to_string(),
            name: self.label.clone(),
            source: path.clone(),
            path,
            image: false,
            directory: self.directory,
        }
    }
}

pub(crate) enum Nodes {
    Loading,
    Failed(String),
    Ready(Vec<Choice>),
}
impl From<Result<Vec<Choice>, String>> for Nodes {
    fn from(result: Result<Vec<Choice>, String>) -> Self {
        match result {
            Ok(items) => Self::Ready(items),
            Err(error) => Self::Failed(error),
        }
    }
}
#[derive(Deserialize)]
struct TreeNode {
    path: PathBuf,
    name: String,
    kind: String,
}
pub(crate) fn children(api: &Service, parent: &Path) -> Result<Vec<Choice>, String> {
    let nodes: Vec<TreeNode> = api.call("get_file_tree", json!({"path":parent,"maxDepth":1}))?;
    Ok(nodes
        .into_iter()
        .filter(|node| {
            let mut components = node.path.components();
            matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
        })
        .map(|node| Choice {
            path: parent.join(node.path),
            label: node.name,
            directory: node.kind == "dir",
            conversation: None,
        })
        .collect())
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Page {
    Paged { items: Vec<Artifact>, total: usize },
    Legacy(Vec<Artifact>),
}
pub(crate) fn artifact_page(api: &Service, folder: Option<i32>, page: usize) -> Result<(usize, Vec<Choice>), String> {
    const PAGE_SIZE: usize = 100;
    let result: Page = api.call(
        "list_task_artifacts",
        json!({"folderId":folder, "page":page, "pageSize":PAGE_SIZE,
        "conversationId":null,"messageId":null,"search":null,"latestTurnOnly":false}),
    )?;
    let (pages, items) = match result {
        Page::Paged { items, total } => (total.div_ceil(PAGE_SIZE), items),
        Page::Legacy(items) => (1, items),
    };
    Ok((
        pages,
        items
            .into_iter()
            .filter(|a| a.status == "available" && a.kind != "url")
            .map(|a| Choice {
                path: a.path.into(),
                label: a.display_name,
                directory: a.kind == "directory",
                conversation: a.conversation_title.filter(|s| !s.is_empty()),
            })
            .collect(),
    ))
}

impl Picker {
    pub(super) fn load_artifacts(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.project.as_ref().map(|p| p.id) else {
            self.artifacts = Nodes::Ready(Vec::new());
            return;
        };
        self.artifacts = Nodes::Loading;
        let service = self.api.clone();
        cx.spawn(async move |view, cx| {
            let mut entries = Vec::new();
            let mut page = 1;
            loop {
                if view.upgrade().is_none() {
                    return;
                }
                let api = service.clone();
                match cx
                    .background_executor()
                    .spawn(async move { artifact_page(&api, Some(folder), page) })
                    .await
                {
                    Ok((pages, mut items)) => {
                        entries.append(&mut items);
                        if page < pages {
                            page += 1;
                            continue;
                        }
                        let _ = view.update(cx, |s, cx| {
                            s.artifacts = Nodes::Ready(entries);
                            cx.notify();
                        });
                    }
                    Err(error) => {
                        let _ = view.update(cx, |s, cx| {
                            s.artifacts = Nodes::Failed(error);
                            cx.notify();
                        });
                    }
                }
                break;
            }
        })
        .detach();
    }
    pub(super) fn load_directory(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if matches!(
            self.directories.get(&path),
            Some(Nodes::Loading | Nodes::Ready(_))
        ) {
            return;
        }
        self.directories.insert(path.clone(), Nodes::Loading);
        self.trim_directories(&path);
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let parent = path.clone();
            let result = cx
                .background_executor()
                .spawn(async move { children(&api, &parent) })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.directories.insert(path.clone(), result.into());
                s.trim_directories(&path);
                cx.notify();
            });
        })
        .detach();
    }
    fn trim_directories(&mut self, keep: &Path) {
        const MAX_CACHED_DIRECTORIES: usize = 24;
        while self.directories.len() > MAX_CACHED_DIRECTORIES {
            let candidate = self
                .directories
                .keys()
                .find(|path| {
                    path.as_path() != keep
                        && !self.expanded.contains(*path)
                        && self
                            .project
                            .as_ref()
                            .is_none_or(|p| Path::new(&p.path) != path.as_path())
                        && !matches!(self.directories.get(*path), Some(Nodes::Loading))
                })
                .cloned();
            let Some(candidate) = candidate else { break };
            self.directories.remove(&candidate);
        }
    }
}
