use crate::process_data::Step;
use serde_json::Value;
use std::{collections::HashMap, rc::Rc};

#[derive(PartialEq)]
pub(super) enum Block {
    Text(String),
    Image,
    Step(Step),
    Result { id: Option<String>, step: Step },
}

#[derive(PartialEq)]
pub(super) struct Record {
    pub key: String,
    pub role: &'static str,
    pub blocks: Vec<Block>,
    duration: Option<u64>,
    end: Option<i64>,
    pub timestamp: String,
}

impl Record {
    pub fn read(raw: &Value, offset: usize) -> Self {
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
            key,
            role,
            blocks,
            duration: raw["duration_ms"].as_u64(),
            end: raw["completed_at"]
                .as_str()
                .and_then(|s| crate::relative_time::MessageTime::parse(s, false))
                .map(|t| t.millis),
            timestamp: raw["timestamp"].as_str().unwrap_or_default().to_owned(),
        }
    }
}

impl Block {
    fn read(block: &Value, source: &str, index: usize) -> Option<Self> {
        let value = |key: &str| block[key].as_str().unwrap_or("");
        let id = block["tool_use_id"].as_str().filter(|id| !id.is_empty());
        let index_key = |kind| format!("{kind}:{source}:{index}");
        match value("type") {
            "text" if !value("text").trim().is_empty() => Some(Self::Text(value("text").into())),
            "image" | "image_generation" => Some(Self::Image),
            "thinking" => Some(Self::Step(Step::new(
                index_key("thinking"),
                "思考",
                value("text"),
                "",
            ))),
            "tool_use" => Some(Self::Step(Step::new(
                id.map(|s| format!("tool:{s}"))
                    .unwrap_or_else(|| index_key("call")),
                block["tool_name"].as_str().unwrap_or("调用工具"),
                value("input_preview"),
                "completed",
            ))),
            "tool_result" => Some(Self::Result {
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

pub(super) struct Projection {
    pub content: String,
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
                    .map(move |(index, block)| (&r.key, index, block))
            })
            .collect();
        let final_start = blocks
            .iter()
            .rposition(|(_, _, b)| matches!(b, Block::Text(_)))
            .map_or(blocks.len(), |last| {
                blocks[..last]
                    .iter()
                    .rposition(|(_, _, b)| !matches!(b, Block::Text(_)))
                    .map_or(0, |separator| separator + 1)
            });
        let mut content = Vec::new();
        let mut steps = Vec::new();
        let mut calls = HashMap::new();
        for (position, (key, index, block)) in blocks.into_iter().enumerate() {
            match block {
                Block::Text(s) if !assistant || position >= final_start => content.push(s.as_str()),
                Block::Image => content.push("〔图片〕"),
                Block::Text(s) => {
                    steps.push(Step::new(format!("text:{key}:{index}"), "说明", s, ""))
                }
                Block::Step(step) if assistant => {
                    if step.key.starts_with("tool:") {
                        calls.insert(&step.key, steps.len());
                    }
                    steps.push(step.clone());
                }
                Block::Result { id, step } if assistant => {
                    if let Some(slot) = id.as_ref().and_then(|key| calls.get(key)) {
                        steps[*slot].finish(step);
                    } else {
                        steps.push(step.clone());
                    }
                }
                Block::Step(step) if step.key.starts_with("thinking:") => {
                    content.push(&step.detail)
                }
                _ => {}
            }
        }
        Self {
            content: content.join("\n\n"),
            steps,
            duration: duration(records),
        }
    }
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
