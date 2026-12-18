//! 按实际提交位置恢复旧图和工具输出图片，只改写请求副本。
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
// 每次仅替换明确被拒的一个位置，限制连续坏图触发的额外模型请求。
const MAX_DOWNLOAD_RECOVERIES: usize = 3;
const UNAVAILABLE: &str = "[An image could not be downloaded. Its visual content is unavailable.]";
const OMITTED: &str =
    "[An earlier image was omitted because the model's image input limit was exceeded.]";
static IMAGE_QUOTA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^input\[[0-9]+\]:\s*no download quota left for url images:")
        .expect("valid image quota error")
});
static FAILED_LOCATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^input\[([0-9]+)\]\.(content|output)\[([0-9]+)\]\s*:\s*failed to download image from ")
        .expect("valid image error location")
});

#[derive(Default)]
pub(super) struct RejectedImages {
    downloads: Mutex<VecDeque<[u8; 32]>>,
    budget_turn: Mutex<Option<(String, String)>>,
}

#[derive(Default)]
pub(super) struct SubmittedImages {
    // 只保留位置与指纹，不保留图片、URL 或请求正文。
    slots: Vec<((usize, bool, usize), [u8; 32])>,
    historical_count: usize,
}

#[derive(Default)]
pub(super) struct ImageRetries {
    retried: Vec<[u8; 32]>,
    pub(super) without_old_images: bool,
}

impl RejectedImages {
    pub(super) fn omitted_in_turn(&self, turn_id: Option<&str>, model: &str) -> bool {
        self.budget_turn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(|(turn, previous_model)| {
                Some(turn.as_str()) == turn_id && previous_model == model
            })
    }

    pub(super) fn record_budget_recovery(&self, turn_id: Option<&str>, model: &str) {
        if let Some(turn) = turn_id {
            *self
                .budget_turn
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some((turn.to_owned(), model.to_owned()));
        }
    }

    pub(super) fn prepare(
        &self,
        input: &mut [ResponseItem],
        model: &str,
        omit_old_images: bool,
    ) -> SubmittedImages {
        let mut submitted = SubmittedImages::default();
        let boundary = input
            .iter()
            .rposition(|item| {
                matches!(item, ResponseItem::Message { role, .. } if role == "user")
                    && crate::context_manager::is_user_turn_boundary(item)
            })
            .unwrap_or_default();
        let known = self
            .downloads
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        for (index, item) in input.iter_mut().enumerate() {
            let historical = index < boundary;
            let mut rejected = |output: bool, part, owner: &str, image: &ImageReference| {
                // 本轮用户附件必须保留。工具输出只有在该图片被明确拒绝后才降级。
                if !historical && !output {
                    return None;
                }
                if historical && omit_old_images {
                    return Some(OMITTED);
                }
                let key = fingerprint((model, owner), (index, output, part), image);
                if known.contains(&key) {
                    return Some(UNAVAILABLE);
                }
                submitted.historical_count += usize::from(historical);
                submitted.slots.push(((index, output, part), key));
                None
            };
            project_item(item, &mut rejected);
        }
        submitted
    }

    pub(super) fn remember(
        &self,
        error: &ApiError,
        submitted: &SubmittedImages,
        retries: &mut ImageRetries,
    ) -> bool {
        let Some(rejection) = image_rejection(error) else {
            return false;
        };
        let ImageRejection::Download(location) = rejection else {
            if submitted.historical_count == 0 || retries.without_old_images {
                return false;
            }
            retries.without_old_images = true;
            tracing::warn!(
                historical_images = submitted.historical_count,
                "model rejected the image budget before generation"
            );
            return true;
        };
        let Some((_, key)) = submitted.slots.iter().find(|(slot, _)| *slot == location) else {
            return false;
        };
        if retries.retried.len() >= MAX_DOWNLOAD_RECOVERIES || retries.retried.contains(key) {
            return false;
        }
        retries.retried.push(*key);
        let mut known = self
            .downloads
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
            attempt = retries.retried.len(),
            "upstream rejected an image before generation"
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
    rejected: &mut impl FnMut(bool, usize, &str, &ImageReference) -> Option<&'static str>,
) {
    match item {
        ResponseItem::Message {
            id, role, content, ..
        } if role == "user" => {
            for (i, part) in content.iter_mut().enumerate() {
                if let ContentItem::InputImage { image, .. } = part
                    && let Some(reason) =
                        rejected(false, i, id.as_deref().unwrap_or_default(), image)
                {
                    *part = ContentItem::InputText {
                        text: unavailable_text(image, reason),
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
    rejected: &mut impl FnMut(bool, usize, &str, &ImageReference) -> Option<&'static str>,
) {
    if let Some(parts) = output.content_items_mut() {
        for (i, part) in parts.iter_mut().enumerate() {
            if let FunctionCallOutputContentItem::InputImage { image, .. } = part
                && let Some(reason) = rejected(true, i, owner, image)
            {
                *part = FunctionCallOutputContentItem::InputText {
                    text: unavailable_text(image, reason),
                };
            }
        }
    }
}

fn unavailable_text(image: &ImageReference, reason: &str) -> String {
    if let ImageReference::File { file_id } = image
        && super::image_references::valid_image_id(file_id)
    {
        return format!("{reason} Original image resource for view_image: {file_id}");
    }
    reason.into()
}

enum ImageRejection {
    Download((usize, bool, usize)),
    Budget,
}

fn image_rejection(error: &ApiError) -> Option<ImageRejection> {
    let ApiError::Transport(TransportError::Http {
        status,
        body: Some(body),
        ..
    }) = error
    else {
        return None;
    };
    if !matches!(
        *status,
        http::StatusCode::BAD_REQUEST | http::StatusCode::PAYLOAD_TOO_LARGE
    ) {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let error = value.get("error")?;
    let code = error.get("code")?.as_str()?;
    if *status == http::StatusCode::PAYLOAD_TOO_LARGE {
        // Fusion 仲裁候选耗尽后，部分版本会用 upstream_failed 包装原始限制。
        let described_limit = code == "upstream_failed" && error.get("message")?.as_str()?.starts_with(
            "image input exceeds the selected DeepSeek candidate's byte, count or dimension limit");
        return (code == "deepseek_image_limit" || described_limit)
            .then_some(ImageRejection::Budget);
    }
    if code != "invalid_request_error" {
        return None;
    }
    let message = error.get("message")?.as_str()?.trim_start();
    if IMAGE_QUOTA.is_match(message) {
        return Some(ImageRejection::Budget);
    }
    let parts = FAILED_LOCATION.captures(message)?;
    Some(ImageRejection::Download((
        parts[1].parse().ok()?,
        parts[2].eq_ignore_ascii_case("output"),
        parts[3].parse().ok()?,
    )))
}
