use crate::selector_data::Model;
use std::collections::HashMap;

#[derive(Clone)]
pub(super) enum Row {
    Header(String),
    Model(Model),
}

pub(super) fn rows(models: &[Model], query: &str) -> Vec<Row> {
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
