use crate::{message_image::Picture, process_data::Step};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::{collections::HashMap, rc::Rc};

#[derive(PartialEq)]
pub(super) enum Block {
    Text(String),
    Image(Arc<Picture>),
    Resource(crate::history_references::resources::Resource),
    Step(Step),
    Result {
        id: Option<String>,
        step: Step,
        images: Vec<Arc<Picture>>,
    },
}

#[derive(PartialEq)]
pub(super) struct Record {
    pub key: String,
    pub artifacts: Vec<crate::reply_artifacts::Evidence>,
    pub fork_target: Option<(String, String)>,
    pub role: &'static str,
    pub blocks: Vec<Block>,
    pub plain_user_text: bool,
    duration: Option<u64>,
    end: Option<i64>,
    pub timestamp: String,
    pub timestamp_ms: Option<i64>,
    pub completed_at: String,
    pub model: Option<String>,
    pub usage: Option<crate::turn_usage::Usage>,
}

impl Record {
    pub fn read(raw: &Value, offset: usize, page: &Value) -> Self {
        let key = raw["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("history:{offset}"));
        let role = match raw["role"].as_str() {
            Some("user") => "user",
            Some("system") => "system",
            _ => "assistant",
        };
        let blocks = raw["blocks"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(index, block)| Block::read(block, &key, index))
            .collect();
        Self {
            artifacts: crate::reply_artifacts::evidence(&raw["blocks"], &key),
            key,
            fork_target: page["summary"]["external_id"]
                .as_str()
                .zip(raw["fork_message_id"].as_str())
                .filter(|(s, m)| !s.is_empty() && !m.is_empty())
                .map(|(s, m)| (s.to_owned(), m.to_owned())),
            role,
            blocks,
            plain_user_text: role == "user"
                && raw["blocks"].as_array().is_some_and(|items| {
                    items
                        .iter()
                        .all(|block| block["type"] == "text" && block["text"].is_string())
                }),
            duration: raw["duration_ms"].as_u64(),
            end: raw["completed_at"]
                .as_str()
                .and_then(|s| crate::relative_time::MessageTime::parse(s, false))
                .map(|t| t.millis),
            completed_at: raw["completed_at"].as_str().unwrap_or("").into(),
            model: raw["model"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned),
            usage: crate::turn_usage::Usage::read(raw, page),
            timestamp: raw["timestamp"].as_str().unwrap_or_default().to_owned(),
            timestamp_ms: crate::turn_completion::millis(&raw["timestamp"]),
        }
    }

    pub(super) fn matches_completion(
        &self,
        completion: &crate::turn_completion::Completion,
    ) -> bool {
        self.role == "assistant"
            && (self.key == completion.id
                || self
                    .end
                    .or(self.timestamp_ms)
                    .is_some_and(|t| completion.contains(t)))
    }
}

impl Block {
    fn read(block: &Value, source: &str, index: usize) -> Option<Self> {
        let value = |key: &str| block[key].as_str().unwrap_or("");
        let id = block["tool_use_id"].as_str().filter(|id| !id.is_empty());
        let index_key = |kind| format!("{kind}:{source}:{index}");
        match value("type") {
            "text" if !value("text").trim().is_empty() => Some(Self::Text(value("text").into())),
            "gpui_pending_image" => Some(Self::Image(crate::message_image::Picture::attachment(
                PathBuf::from(value("local_path")),
                value("name").to_owned(),
                value("mime_type").to_owned(),
            ))),
            "image" | "image_generation" => Some(Self::Image(Picture::read(block))),
            "resource_link" if !value("uri").is_empty() => Some(Self::Resource(
                crate::history_references::resources::Resource {
                    name: value("name").to_owned(),
                    uri: value("uri").to_owned(),
                },
            )),
            "thinking" if !value("text").trim().is_empty() => Some(Self::Step(Step::new(
                index_key("thinking"),
                "思考",
                value("text"),
                "",
            ))),
            "tool_use" => Some(Self::Step(Step::tool(
                id.map(|s| format!("tool:{s}"))
                    .unwrap_or_else(|| index_key("call")),
                (
                    block["tool_name"].as_str().unwrap_or("调用工具"),
                    &serde_json::from_str(value("input_preview"))
                        .unwrap_or_else(|_| Value::String(value("input_preview").into())),
                    &block["meta"],
                ),
                "completed",
            ))),
            "tool_result" => Some(Self::Result {
                images: Picture::tool_result(block),
                id: id.map(|s| format!("tool:{s}")),
                step: Step::new(
                    index_key("result"),
                    "工具结果",
                    value("output_preview"),
                    if block["is_error"] == true {
                        "failed"
                    } else {
                        "completed"
                    },
                ),
            }),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum Item {
    Text(std::ops::Range<usize>),
    Image(usize),
    Steps(std::ops::Range<usize>),
}

pub(super) struct Projection {
    pub order: Vec<Item>,
    pub content: String,
    pub pictures: Vec<(usize, Arc<Picture>)>,
    pub resources: Vec<crate::history_references::resources::Resource>,
    pub steps: Vec<Step>,
    pub duration: Option<u64>,
}

impl Projection {
    pub fn group(records: &[Rc<Record>]) -> Self {
        let assistant = records[0].role == "assistant";
        let blocks: Vec<_> = records
            .iter()
            .flat_map(|r| {
                r.blocks
                    .iter()
                    .enumerate()
                    .map(move |(index, block)| (r.key.as_str(), index, block))
            })
            .collect();
        let final_start = final_text(&blocks);
        let image_calls: std::collections::HashSet<_> = blocks
            .iter()
            .filter_map(|(_, _, block)| match block {
                Block::Result {
                    id: Some(id),
                    images,
                    ..
                } if !images.is_empty() => Some(id.as_str()),
                _ => None,
            })
            .collect();
        let mut result = Self {
            order: Vec::new(),
            content: String::new(),
            pictures: Vec::new(),
            resources: Vec::new(),
            steps: Vec::new(),
            duration: duration(records),
        };
        let mut calls = HashMap::new();
        for (position, (key, index, block)) in blocks.iter().enumerate() {
            if matches!(block, Block::Step(step) if image_calls.contains(step.key.as_str())) {
                continue;
            }
            if !assistant {
                result.prompt_block(block);
                continue;
            }
            let prior = (
                result.content.len(),
                result.pictures.len(),
                result.steps.len(),
            );
            result.append((key, *index, block), position >= final_start, &mut calls);
            result.track(prior);
        }
        result
    }

    fn track(&mut self, (text, images, steps): (usize, usize, usize)) {
        if self.content.len() > text {
            if let Some(Item::Text(range)) = self.order.last_mut() {
                range.end = self.content.len();
            } else {
                self.order.push(Item::Text(text..self.content.len()));
            }
        }
        self.order
            .extend((images..self.pictures.len()).map(Item::Image));
        if self.steps.len() > steps {
            if let Some(Item::Steps(range)) = self.order.last_mut() {
                range.end = self.steps.len();
            } else {
                self.order.push(Item::Steps(steps..self.steps.len()));
            }
        }
    }

    fn prompt_block(&mut self, block: &Block) {
        match block {
            Block::Text(text) => {
                let text = crate::history_references::resources::collect(text, &mut self.resources);
                if !text.trim().is_empty() {
                    append_text(&mut self.content, &text);
                }
            }
            Block::Resource(resource) => {
                if !self.resources.contains(resource) {
                    self.resources.push(resource.clone());
                }
            }
            Block::Image(image) => self.pictures.push((self.content.len(), image.clone())),
            Block::Step(step) if step.key.starts_with("thinking:") => {
                append_text(&mut self.content, &step.detail)
            }
            _ => {}
        }
    }

    fn append<'a>(
        &mut self,
        (key, index, block): (&str, usize, &'a Block),
        final_text: bool,
        calls: &mut HashMap<&'a str, usize>,
    ) {
        match block {
            Block::Text(text) if final_text => append_text(&mut self.content, text),
            Block::Resource(_) => {}
            Block::Text(text) => {
                for (chunk, part) in crate::summary_text::segments(text).into_iter().enumerate() {
                    self.steps.push(Step::new(
                        format!("text:{key}:{index}:{chunk}"),
                        "说明",
                        part,
                        "",
                    ));
                }
            }
            Block::Image(image) => self.pictures.push((self.content.len(), image.clone())),
            Block::Step(step) => {
                if step.key.starts_with("tool:") {
                    calls.insert(&step.key, self.steps.len());
                }
                self.steps.push(step.clone());
            }
            Block::Result { id, step, images } => {
                if !images.is_empty() {
                    self.pictures.extend(
                        images
                            .iter()
                            .map(|image| (self.content.len(), image.clone())),
                    );
                } else if let Some(slot) = id.as_deref().and_then(|key| calls.get(key)) {
                    self.steps[*slot].finish(step);
                } else {
                    self.steps.push(step.clone());
                }
            }
        }
    }
}

fn final_text(blocks: &[(&str, usize, &Block)]) -> usize {
    blocks
        .iter()
        .rposition(|(_, _, b)| matches!(b, Block::Text(_)))
        .map_or(blocks.len(), |last| {
            blocks[..last]
                .iter()
                .rposition(|(_, _, b)| !matches!(b, Block::Text(_)))
                .map_or(0, |separator| separator + 1)
        })
}

fn append_text(content: &mut String, text: &str) {
    if !content.is_empty() {
        content.push_str("\n\n");
    }
    content.push_str(text);
}

fn duration(records: &[Rc<Record>]) -> Option<u64> {
    let mut total = None;
    let mut intervals = Vec::new();
    for record in records {
        let Some(ms) = record.duration else { continue };
        let sum = total.get_or_insert(0_u64);
        if let Some(end) = record.end {
            intervals.push((
                end.saturating_sub(i64::try_from(ms).unwrap_or(i64::MAX)),
                end,
            ));
        } else {
            *sum = sum.saturating_add(ms);
        }
    }
    intervals.sort_unstable();
    let mut previous_end = i64::MIN;
    for (start, end) in intervals {
        let ms = end.saturating_sub(previous_end.max(start)).max(0) as u64;
        total = total.map(|sum| sum.saturating_add(ms));
        previous_end = previous_end.max(end);
    }
    total
}
