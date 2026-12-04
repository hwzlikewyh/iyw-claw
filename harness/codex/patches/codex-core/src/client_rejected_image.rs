//! 用实际提交的 Responses 输入定位旧图片。恢复只改写请求副本。
use std::collections::VecDeque;
use std::sync::{LazyLock, Mutex};

use codex_api::{ApiError, TransportError};
use codex_protocol::models::{
    ContentItem, FunctionCallOutputContentItem, FunctionCallOutputPayload, ImageReference,
    ResponseItem,
};
use regex_lite::Regex;
use sha2::{Digest, Sha256};

const MAX_REMEMBERED: usize = 128;
const UNAVAILABLE: &str =
    "[An image from an earlier turn could not be downloaded. Its visual content is unavailable.]";
static FAILED_LOCATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^input\[([0-9]+)\]\.(content|output)\[([0-9]+)\]\s*:\s*failed to download image from ")
        .expect("valid image error location")
});

#[derive(Default)]
pub(super) struct RejectedImages(Mutex<VecDeque<[u8; 32]>>);

#[derive(Default)]
pub(super) struct SubmittedImages {
    // 只保留位置与指纹，不保留图片、URL 或请求正文。
    slots: Vec<((usize, bool, usize), [u8; 32])>,
}

impl RejectedImages {
    pub(super) fn prepare(&self, input: &mut [ResponseItem], model: &str) -> SubmittedImages {
        let mut submitted = SubmittedImages::default();
        let boundary = input
            .iter()
            .rposition(|item| {
                matches!(item, ResponseItem::Message { role, .. } if role == "user")
                    && crate::context_manager::is_user_turn_boundary(item)
            })
            .unwrap_or_default();
        let known = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        for (index, item) in input[..boundary].iter_mut().enumerate() {
            let mut rejected = |output, part, owner: &str, image: &ImageReference| {
                let key = fingerprint((model, owner), (index, output, part), image);
                if known.contains(&key) {
                    return true;
                }
                submitted.slots.push(((index, output, part), key));
                false
            };
            project_item(item, &mut rejected);
        }
        submitted
    }

    pub(super) fn remember(&self, error: &ApiError, submitted: &SubmittedImages) -> bool {
        let Some(location) = rejected_location(error) else {
            return false;
        };
        let Some((_, key)) = submitted.slots.iter().find(|(slot, _)| *slot == location) else {
            return false;
        };
        let mut known = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !known.contains(key) {
            if known.len() >= MAX_REMEMBERED {
                known.pop_front();
            }
            known.push_back(*key);
        }
        tracing::warn!(
            input_index = location.0,
            tool_output = location.1,
            part_index = location.2,
            "upstream rejected a historical image before generation"
        );
        true
    }
}

fn fingerprint(
    (model, owner): (&str, &str),
    (index, output, part): (usize, bool, usize),
    image: &ImageReference,
) -> [u8; 32] {
    let source = match image {
        ImageReference::Inline { image_url } => image_url,
        ImageReference::File { file_id } => file_id,
    };
    let mut hash = Sha256::new();
    for field in [model, owner, source] {
        hash.update(field.len().to_le_bytes());
        hash.update(field.as_bytes());
    }
    // 旧消息可能没有稳定 ID，不能把同一张图片的其他出现位置一起跳过。
    if owner.is_empty() {
        hash.update(index.to_le_bytes());
    }
    hash.update([u8::from(output)]);
    hash.update(part.to_le_bytes());
    hash.finalize().into()
}

fn project_item(
    item: &mut ResponseItem,
    rejected: &mut impl FnMut(bool, usize, &str, &ImageReference) -> bool,
) {
    match item {
        ResponseItem::Message {
            id, role, content, ..
        } if role == "user" => {
            for (i, part) in content.iter_mut().enumerate() {
                if let ContentItem::InputImage { image, .. } = part
                    && rejected(false, i, id.as_deref().unwrap_or_default(), image)
                {
                    *part = ContentItem::InputText {
                        text: unavailable_text(image),
                    };
                }
            }
        }
        ResponseItem::FunctionCallOutput {
            call_id, output, ..
        } => {
            project_output(output, call_id.as_deref().unwrap_or_default(), rejected);
        }
        ResponseItem::CustomToolCallOutput {
            call_id, output, ..
        } => {
            project_output(output, call_id, rejected);
        }
        _ => {}
    }
}

fn project_output(
    output: &mut FunctionCallOutputPayload,
    owner: &str,
    rejected: &mut impl FnMut(bool, usize, &str, &ImageReference) -> bool,
) {
    if let Some(parts) = output.content_items_mut() {
        for (i, part) in parts.iter_mut().enumerate() {
            if let FunctionCallOutputContentItem::InputImage { image, .. } = part
                && rejected(true, i, owner, image)
            {
                *part = FunctionCallOutputContentItem::InputText {
                    text: unavailable_text(image),
                };
            }
        }
    }
}

fn unavailable_text(image: &ImageReference) -> String {
    if let ImageReference::File { file_id } = image
        && super::image_references::valid_image_id(file_id)
    {
        return format!("{UNAVAILABLE} Original image resource for view_image: {file_id}");
    }
    UNAVAILABLE.into()
}

fn rejected_location(error: &ApiError) -> Option<(usize, bool, usize)> {
    let ApiError::Transport(TransportError::Http {
        status: http::StatusCode::BAD_REQUEST,
        body: Some(body),
        ..
    }) = error
    else {
        return None;
    };
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let error = value.get("error")?;
    if error.get("code")?.as_str()? != "invalid_request_error" {
        return None;
    }
    let parts = FAILED_LOCATION.captures(error.get("message")?.as_str()?.trim_start())?;
    Some((
        parts[1].parse().ok()?,
        parts[2].eq_ignore_ascii_case("output"),
        parts[3].parse().ok()?,
    ))
}
