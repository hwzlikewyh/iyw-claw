use crate::selector_data::Model;
use std::collections::HashMap;

#[derive(Clone)]
pub(super) enum Row {
    Header(String),
    Model(Model),
}

pub(super) fn rows(models: &[Model], query: &str) -> Vec<Row> {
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
    let query = query.trim().to_lowercase();
    let mut result = Vec::new();
    for (prefix, mut models) in buckets {
        if models.is_empty() {
            continue;
        }
        let shared = models[0]
            .name
            .split_once('/')
            .map(|(a, _)| a.trim())
            .filter(|a| prefix.is_some() && !a.is_empty())
            .filter(|head| {
                models.iter().all(|m| {
                    m.name
                        .split_once('/')
                        .is_some_and(|(a, b)| a.trim() == *head && !b.trim().is_empty())
                })
            })
            .filter(|head| models.len() > 1 || prefix.as_deref() == Some(*head))
            .map(str::to_owned);
        let header = if single && shared.is_none() {
            None
        } else {
            shared.clone().or(prefix)
        };
        if shared.is_some() {
            for model in &mut models {
                model.name = model.name.split_once('/').unwrap().1.trim().into();
            }
        }
        models.retain(|m| {
            query.is_empty()
                || m.name.to_lowercase().contains(&query)
                || m.id.to_lowercase().contains(&query)
        });
        if models.is_empty() {
            continue;
        }
        if let Some(header) = header {
            result.push(Row::Header(header));
        }
        result.extend(models.into_iter().map(Row::Model));
    }
    result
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
    let query = query.trim().to_lowercase();
    let mut rows = Vec::new();
    for (name, mut models) in groups {
        models.retain(|m| m.name.to_lowercase().contains(&query) || m.id.to_lowercase().contains(&query));
        if models.is_empty() { continue; }
        if !name.is_empty() { rows.push(Row::Header(name)); }
        rows.extend(models.into_iter().map(Row::Model));
    }
    rows
}
