use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize)]
pub(super) struct Branches {
    pub local: Vec<String>,
    pub remote: Vec<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Action {
    Group(String),
    Branch { name: String, remote: bool },
}

pub(super) struct Row {
    pub label: String,
    pub depth: usize,
    pub action: Option<Action>,
}

#[derive(Default)]
struct Node {
    full: Option<String>,
    children: BTreeMap<String, Node>,
    count: usize,
}

impl Node {
    fn insert(&mut self, display: &str, full: &str) {
        let mut node = self;
        for part in display.split('/') {
            node = node.children.entry(part.into()).or_default();
            node.count += 1;
        }
        node.full = Some(full.into());
    }
}

struct Tree<'a> {
    open: &'a BTreeSet<String>,
    rows: Vec<Row>,
}

impl Tree<'_> {
    fn group(&mut self, key: String, label: String, depth: usize) -> bool {
        let expanded = self.open.contains(&key);
        self.rows.push(Row { label, depth, action: Some(Action::Group(key)) });
        expanded
    }

    fn nodes(&mut self, node: &Node, prefix: &str, depth: usize, remote: bool) {
        let mut children: Vec<_> = node.children.iter().collect();
        children.sort_by_cached_key(|(s, n)| (n.count == 1, s.to_lowercase()));
        for (name, mut child) in children {
            let mut label = name.clone();
            while child.full.is_none() && child.children.len() == 1 {
                let (next, n) = child.children.first_key_value().unwrap();
                label.push('/');
                label.push_str(next);
                child = n;
            }
            let key = format!("{prefix}/{label}");
            if let Some(full) = &child.full {
                self.rows.push(leaf(label, full, depth, remote));
            } else if self.group(key.clone(), format!("{label}/  {}", child.count), depth) {
                self.nodes(child, &key, depth + 1, remote);
            }
        }
    }
}

fn leaf(label: String, name: &str, depth: usize, remote: bool) -> Row {
    Row { label, depth, action: Some(Action::Branch { name: name.into(), remote }) }
}

impl Branches {
    pub fn rows(&self, query: &str, open: &BTreeSet<String>) -> Vec<Row> {
        let query = query.trim().to_lowercase();
        let mut tree = Tree { open, rows: vec![] };
        for (remote, refs, title) in [(false, &self.local, "本地分支"), (true, &self.remote, "远程分支")]
        {
            let start = tree.rows.len();
            tree.rows.push(Row { label: format!("{title} ({})", refs.len()), depth: 0, action: None });
            if !query.is_empty() {
                tree.rows.extend(
                    refs.iter()
                        .filter(|s| s.to_lowercase().contains(&query))
                        .map(|s| leaf(s.clone(), s, 0, remote)),
                );
            } else if remote {
                remote_tree(refs, &mut tree);
            } else {
                let mut root = Node::default();
                for name in refs {
                    root.insert(name, name);
                }
                tree.nodes(&root, "local", 0, false);
            }
            if tree.rows.len() == start + 1 {
                tree.rows.pop();
            }
        }
        tree.rows
    }
}

fn remote_tree(refs: &[String], tree: &mut Tree) {
    let mut remotes = BTreeMap::<&str, Node>::new();
    for full in refs {
        let (remote, name) = full.split_once('/').unwrap_or(("", full));
        remotes.entry(remote).or_default().insert(name, full);
    }
    let multiple = remotes.len() > 1;
    for (name, root) in remotes {
        let key = format!("remote/{name}");
        let count: usize = root.children.values().map(|n| n.count).sum();
        if !multiple || tree.group(key.clone(), format!("{name}  {count}"), 0) {
            tree.nodes(&root, &key, usize::from(multiple), true);
        }
    }
}
