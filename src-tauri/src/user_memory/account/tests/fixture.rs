use super::super::protocol;
use axum::{extract::State, http::HeaderMap, Json};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub(super) struct Account {
    items: Vec<Value>,
    removed: BTreeSet<String>,
    version: usize,
}
pub(super) type Storage = Arc<Mutex<BTreeMap<String, Account>>>;

pub(super) async fn exchange(
    State(rows): State<Storage>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    let account = headers["token"].to_str().unwrap();
    let scope = protocol::key("account", account);
    let mut rows = rows.lock().unwrap();
    let row = rows.entry(scope.clone()).or_default();
    let batch = body["upserts"].as_array().cloned().unwrap_or_default();
    let remove = body["remove"].as_array().cloned().unwrap_or_default();
    if !batch.is_empty() || !remove.is_empty() {
        if body["version"] != row.version.to_string() || body["scope"] != scope {
            return Json(json!({"code":0,"data":{"errorCode":"memory_conflict"}}));
        }
        row.version += 1;
        for key in &remove {
            row.removed.insert(key.as_str().unwrap().into());
        }
        row.items.retain(|i| !remove.contains(&i["key"]));
        for item in batch {
            let key = item["key"].as_str().unwrap();
            if body["restore"]
                .as_array()
                .is_some_and(|keys| keys.contains(&item["key"]))
            {
                row.removed.remove(key);
            }
            if !row.removed.contains(key) && !row.items.iter().any(|v| v["key"] == key) {
                row.items.push(item);
            }
        }
    }
    Json(
        json!({"code":1,"data":{"scope":scope,"items":row.items,"removed":row.removed,
        "version":row.version.to_string()}}),
    )
}
