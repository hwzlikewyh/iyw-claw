use super::routes::Group;
use crate::{selector_data::Model, selector_state::Catalog};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Key {
    Group(String),
    Model(String),
}

pub(super) enum Row {
    Header(String),
    Group(Arc<Group>),
    Model(Model),
}

impl Row {
    pub(super) fn matches(&self, key: &Key) -> bool {
        match (self, key) {
            (Self::Group(group), Key::Group(id)) => &group.id == id,
            (Self::Model(model), Key::Model(id)) => &model.id == id,
            _ => false,
        }
    }

    pub(super) fn selectable(&self) -> bool {
        !matches!(self, Self::Header(_))
    }
}

pub(super) fn rows(catalog: &Catalog, query: &str) -> Vec<Row> {
    let query = query.trim().to_lowercase();
    let mut rows: Vec<_> = catalog.routes.groups.iter()
        .filter(|g| query.is_empty() || g.name.to_lowercase().contains(&query))
        .cloned().map(Row::Group).collect();
    rows.extend(model_rows(&catalog.models, &query));
    rows
}

fn model_rows(models: &[Model], query: &str) -> Vec<Row> {
    if models.iter().any(|model| model.display_group.is_some()) {
        return catalog_rows(models, query);
    }
    let mut buckets: Vec<(Option<String>, Vec<Model>)> = vec![(None, Vec::new())];
    let mut indices = HashMap::new();
    for model in models {
        let prefix = model
            .id
            .split_once('/')
            .filter(|(a, b)| !a.is_empty() && !b.is_empty())
            .map(|(a, _)| a.to_owned());
        let index = prefix.as_ref().map_or(0, |prefix| {
            *indices.entry(prefix.clone()).or_insert_with(|| {
                buckets.push((Some(prefix.clone()), Vec::new()));
                buckets.len() - 1
            })
        });
        buckets[index].1.push(model.clone());
    }
    let single = buckets[0].1.is_empty() && buckets.len() == 2;
    let mut result = Vec::new();
    for (prefix, mut bucket) in buckets {
        let shared = prefix.as_deref().and_then(|prefix| shared_name(&bucket, prefix));
        if shared.is_some() {
            for model in &mut bucket {
                if let Some((_, name)) = model.name.split_once('/') { model.name = name.trim().into(); }
            }
        }
        let header = shared.or_else(|| prefix.filter(|_| !single));
        append_models(&mut result, (header, bucket), query);
    }
    result
}

fn shared_name(models: &[Model], prefix: &str) -> Option<String> {
    let (head, _) = models.first()?.name.split_once('/')?;
    let head = head.trim();
    if head.is_empty() || models.len() == 1 && head != prefix { return None; }
    let shared = models.iter().all(|m| m.name.split_once('/')
        .is_some_and(|(a, b)| a.trim() == head && !b.trim().is_empty()));
    shared.then(|| head.to_owned())
}

fn append_models(rows: &mut Vec<Row>, (header, mut models): (Option<String>, Vec<Model>), query: &str) {
    if !query.is_empty() {
        models.retain(|m| m.name.to_lowercase().contains(query) || m.id.to_lowercase().contains(query));
    }
    if models.is_empty() { return; }
    if let Some(header) = header { rows.push(Row::Header(header)); }
    rows.extend(models.into_iter().map(Row::Model));
}

fn catalog_rows(models: &[Model], query: &str) -> Vec<Row> {
    let mut groups: Vec<(String, Vec<Model>)> = Vec::new();
    let mut indices = HashMap::new();
    let mut ungrouped = Vec::new();
    for model in models {
        match model.display_group.as_deref().filter(|s| !s.is_empty()) {
            Some(name) => {
                let index = *indices.entry(name).or_insert_with(|| {
                    groups.push((name.to_owned(), Vec::new()));
                    groups.len() - 1
                });
                groups[index].1.push(model.clone());
            }
            None => ungrouped.push(model.clone()),
        }
    }
    groups.push((String::new(), ungrouped));
    let mut rows = Vec::new();
    for (name, models) in groups {
        append_models(&mut rows, ((!name.is_empty()).then_some(name), models), query);
    }
    rows
}
