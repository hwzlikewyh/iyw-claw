use super::{source::Block, Record};
use crate::message_image::Picture;
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};

/// 后台整理历史。UI 只合并行和更新布局，不再重复解析工具结果及账单。
pub(crate) struct PreparedPage {
    pub(crate) data: Value,
    pub(super) records: Vec<Record>,
    pub(crate) bytes: usize,
}

impl PreparedPage {
    pub(crate) fn read(
        mut data: Value,
        bytes: usize,
        usage: Option<&mut crate::session_usage::SessionUsage>,
    ) -> Self {
        let start = data["history_start"].as_u64().unwrap_or_default() as usize;
        let mut turns = data.get_mut("turns").map(Value::take).unwrap_or_default();
        let mut originals = HashMap::new();
        let mut saved = 0;
        let rows = turns
            .as_array_mut()
            .map(Vec::as_mut_slice)
            .unwrap_or_default();
        let mut records = Vec::with_capacity(rows.len());
        // 倒序取走账单，同一原生回复被追加输入分段时仅末段显示消费。
        for (index, raw) in rows.iter_mut().enumerate().rev() {
            let mut record = Record::read(raw, start + index, &mut data);
            // 实时回复交接只需要文字和时间，工具、图片与引用已由 record 接管。
            if let Some(blocks) = raw.get_mut("blocks").and_then(Value::as_array_mut) {
                saved += discard_previews(blocks, &record);
            }
            saved += compact_pictures(&mut record, &mut originals);
            records.push(record);
        }
        records.reverse();
        saved += compact_outputs(&mut records);
        if let Some(usage) = usage {
            usage.keep_earlier(&mut data);
        }
        if let Some(header) = data.as_object_mut() {
            header.remove("backend_consumption");
            header.insert("turns".into(), turns);
        }
        Self {
            data,
            records,
            bytes: bytes.saturating_sub(saved),
        }
    }
}

// 工具调用只留下标题、来源和交付路径。从缓存预算中扣除释放的输入字节，避免大参数挤走其他页。
fn discard_previews(blocks: &mut Vec<Value>, record: &Record) -> usize {
    let mut inputs = 0usize;
    blocks.retain(|block| {
        if block["type"] == "tool_use" {
            inputs += block["input_preview"].as_str().map_or(0, str::len);
        }
        block["type"] == "text"
    });
    if inputs == 0 {
        return 0;
    }
    for block in &record.blocks {
        if let Block::Step(step) = block {
            inputs = inputs.saturating_sub(step.title.len() + step.key.len());
            for (label, url) in &step.sources.links {
                inputs = inputs.saturating_sub(label.len() + url.len());
            }
        }
    }
    for item in &record.artifacts {
        if let crate::reply_artifacts::Evidence::Present(_, paths) = item {
            inputs = inputs.saturating_sub(paths.iter().map(String::len).sum());
        }
    }
    inputs
}

fn compact_pictures(
    record: &mut Record,
    originals: &mut HashMap<u64, Arc<gpui_kit::Image>>,
) -> usize {
    let mut compact = |image: &mut Arc<Picture>| {
        Arc::get_mut(image).map_or(0, |image| image.compact_inline(originals))
    };
    record
        .blocks
        .iter_mut()
        .map(|block| match block {
            Block::Image(image) => compact(image),
            Block::Result { images, .. } => images.iter_mut().map(&mut compact).sum(),
            _ => 0,
        })
        .sum()
}

fn compact_outputs(records: &mut [Record]) -> usize {
    let mut calls = HashMap::new();
    let mut saved = 0;
    for record in records {
        if record.role != "assistant" {
            calls.clear();
            continue;
        }
        for block in &mut record.blocks {
            match block {
                Block::Step(call) if call.key.starts_with("tool:") => {
                    calls.insert(call.key.as_str(), &*call);
                }
                Block::Result {
                    id: Some(id), step, ..
                } => {
                    // 跨页的孤立结果保留原文，读入前一页时才能配对。
                    if let Some(call) = calls.get(id.as_str()) {
                        saved += call.compact_result(step);
                    }
                }
                _ => {}
            }
        }
    }
    saved
}
