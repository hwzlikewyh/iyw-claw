use super::registration::parsed;
use serde_json::Value;
use std::sync::Arc;

const MAX_GROUPS: usize = 64;
const MAX_LAYERS: usize = 16;
const MAX_LABEL: usize = 80;
const MAX_URL: usize = 4096;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ResultView {
    File { kind: &'static str, url: String, frames: Option<u64> },
    Layers { urls: Vec<String>, names: Vec<String>, partial: bool, uncertain: bool },
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Batch(pub Vec<Arc<ResultView>>);

impl Batch {
    pub(crate) fn contains_source(&self, result: &ResultView) -> bool {
        self.0.iter().any(|old| match (old.as_ref(), result) {
            (ResultView::File { url: a, .. }, ResultView::File { url: b, .. }) => a == b,
            (ResultView::Layers { urls: a, .. }, ResultView::Layers { urls: b, .. }) => a == b,
            _ => false,
        })
    }

    pub(crate) fn extend(&mut self, other: &Self) {
        for result in &other.0 {
            if self.0.len() >= MAX_GROUPS {
                return;
            }
            if !self.contains_source(result) {
                self.0.push(result.clone());
            }
        }
    }

    pub(crate) fn fingerprint(calls: &Value) -> Option<u64> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        let mut found = false;
        for call in array(calls).iter().filter(|v| generation(v)) {
            found = true;
            call["id"].hash(&mut hasher);
            crate::message_image::tool_output(call).hash(&mut hasher);
        }
        found.then(|| hasher.finish())
    }

    pub(crate) fn live(calls: &Value) -> Self {
        let mut batch = Self::default();
        for call in array(calls).iter().filter(|v| generation(v)) {
            let output = crate::message_image::tool_output(call);
            batch.extend(&Self::read(output));
        }
        batch
    }

    pub(super) fn read(output: &Value) -> Self {
        if output.as_str().is_some_and(|s| !s.contains("images") && !s.contains("runs")) {
            return Self::default();
        }
        let root = parsed(output);
        let result = parsed(&root["result"]);
        for node in [&*result, &*root] {
            if !node.is_object() {
                continue;
            }
            let structured = parsed(node.get("structuredContent").unwrap_or(&node["structured_content"]));
            for item in [&*structured, node] {
                if has_images(item) {
                    return Self::groups(item);
                }
            }
            for block in array(&node["content"]) {
                let block = parsed(block);
                let content = parsed(&block["text"]);
                if has_images(&content) {
                    return Self::groups(&content);
                }
            }
        }
        Self::default()
    }

    fn groups(root: &Value) -> Self {
        let mut batch = Self::default();
        let items = root["items"].as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(root));
        for group in items {
            let group = parsed(group);
            let meta = parsed(&group["metadata"]);
            let runs = group["runs"].as_array().or_else(|| meta["runs"].as_array());
            if let Some(runs) = runs {
                for run in runs {
                    batch.run(&parsed(run), &group["type"]);
                    if batch.0.len() >= MAX_GROUPS {
                        return batch;
                    }
                }
            } else {
                batch.run(&group, &Value::Null);
            }
            if batch.0.len() >= MAX_GROUPS {
                break;
            }
        }
        batch
    }

    fn run(&mut self, run: &Value, inherited: &Value) {
        if !matches!(run["status"].as_str(), None | Some("" | "succeeded" | "partial" | "completed")) {
            return;
        }
        let meta = parsed(&run["metadata"]);
        let images = array(&run["images"]);
        if layered(run, &meta, inherited) {
            if let Some(stack) = layers(images, &meta, run["status"] == "partial") {
                self.0.push(Arc::new(stack));
            }
            return;
        }
        for (index, image) in images.iter().enumerate() {
            let Some(url) = image_url(image) else { continue };
            let Some(kind) = file_kind(&meta, url, index) else { continue };
            self.0.push(Arc::new(ResultView::File { kind, url: url.into(), frames: meta["frame_count"].as_u64() }));
            if self.0.len() >= MAX_GROUPS {
                break;
            }
        }
    }
}

fn generation(call: &Value) -> bool {
    let name = call["label"].as_str().unwrap_or("").trim().as_bytes();
    let suffix = b"generate_iyw_image";
    name.len() >= suffix.len()
        && name[name.len() - suffix.len()..]
            .iter()
            .zip(suffix)
            .all(|(&ch, &expected)| ch.eq_ignore_ascii_case(&expected) || ch == b'-' && expected == b'_')
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn has_images(node: &Value) -> bool {
    node["images"].is_array() || node["items"].is_array()
}
fn image_url(input: &Value) -> Option<&str> {
    let url = input.as_str().or_else(|| input["url"].as_str())?;
    if url.len() > MAX_URL {
        return None;
    }
    let parsed = url::Url::parse(url).ok()?;
    (parsed.scheme() == "https" && parsed.username().is_empty() && parsed.password().is_none()).then_some(url)
}
fn layered(run: &Value, meta: &Value, inherited: &Value) -> bool {
    let last = array(&meta["attempts"]).last().map(parsed);
    let kind = last
        .as_ref()
        .and_then(|a| a["type"].as_str())
        .or_else(|| run["type"].as_str())
        .or_else(|| inherited.as_str())
        .or_else(|| run["operation"].as_str());
    matches!(meta["layer_order"].as_str(), Some("returned" | "top_first" | "bottom_first"))
        || meta["explicit_layers"] == true
        || matches!(kind, Some("split-layers" | "separate-layers"))
        || matches!(kind, Some("f_tools" | "g_tools_generate_image")) && meta["output_dimensions"].is_array()
}
fn layers(images: &[Value], meta: &Value, partial: bool) -> Option<ResultView> {
    let mut urls: Vec<_> = images.iter().filter_map(image_url).take(MAX_LAYERS + 1).map(str::to_owned).collect();
    if urls.is_empty() || urls.len() > MAX_LAYERS {
        return None;
    }
    let labels = array(&meta["layer_names"]);
    let names = if labels.len() == urls.len() {
        labels.iter().map(|name| name.as_str().unwrap_or("").trim().chars().take(MAX_LABEL).collect()).collect()
    } else {
        vec![]
    };
    if meta["layer_order"] == "top_first" {
        urls.reverse();
    }
    Some(ResultView::Layers {
        partial: partial || urls.len() < 2 || urls.len() != images.len(),
        uncertain: !matches!(meta["layer_order"].as_str(), Some("bottom_first" | "top_first")),
        urls,
        names,
    })
}
fn file_kind(meta: &Value, url: &str, index: usize) -> Option<&'static str> {
    use crate::workspace_pages::artwork;
    let declared = match meta["output_formats"][index].as_str() {
        Some("gif") => return Some("gif"),
        Some("svg") => return Some("svg"),
        Some(value) if !value.is_empty() => return None,
        _ => meta["output_format"].as_str(),
    };
    if let Some(kind) = artwork::format(url) {
        return Some(kind);
    }
    let path = url::Url::parse(url).ok()?.path().to_ascii_lowercase();
    if matches!(path.rsplit('.').next(), Some("png" | "jpg" | "jpeg" | "webp" | "bmp" | "avif")) {
        return None;
    }
    match declared {
        Some("gif") => Some("gif"),
        Some("svg") => Some("svg"),
        _ => None,
    }
}
