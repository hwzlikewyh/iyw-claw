use super::*;
use crate::selector_data::Model;

pub(super) fn model_label(
    (model, last_model, usage): (&str, Option<&str>, Option<&Usage>),
    work: &Workspace,
    cx: &App,
) -> Div {
    let scope = work.selector_scope();
    let catalog = work.controls.catalogs.get(&scope.0);
    let normalized = model_id(model);
    let matched = catalog.and_then(|c| resolve_model(&c.models, normalized, (last_model, usage)));
    let name = matched
        .filter(|m| !m.name.trim().is_empty() && !model_id(&m.name).eq_ignore_ascii_case(&m.id))
        .map(|m| m.name.as_str())
        .unwrap_or_else(|| {
            if normalized.eq_ignore_ascii_case("deepseek-flash") {
                "DeepSeek Flash"
            } else {
                "模型未知"
            }
        });
    let image = matched
        .and_then(|m| m.icon.as_ref())
        .and_then(|url| work.controls.icons.get(url))
        .and_then(Clone::clone);
    let glyph = image
        .map(|source| img(source).size(px(14.)).into_any_element())
        .unwrap_or_else(|| {
            Icon::from(IconName::Box)
                .size(px(14.))
                .text_color(Colors::get(cx).muted_fg)
                .into_any_element()
        });
    h_flex()
        .min_h(px(32.))
        .min_w_0()
        .px_1()
        .gap(px(6.))
        .child(glyph)
        .child(name.to_owned())
}

fn model_id(value: &str) -> &str {
    value
        .trim()
        .strip_prefix("iyw-claw/")
        .unwrap_or(value.trim())
}

fn words(value: &str) -> Vec<String> {
    value
        .to_ascii_lowercase()
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn matches_alias(id: &str, terms: &[String]) -> bool {
    let mut available = words(id).into_iter();
    terms.iter().all(|term| available.any(|word| word == *term))
}

// 多个版本共用上游简称时，仅在候选范围内按本轮账单或已保存模型消歧。
fn resolve_model<'a>(
    models: &'a [Model],
    normalized: &str,
    (last, usage): (Option<&str>, Option<&Usage>),
) -> Option<&'a Model> {
    if let Some(model) = models
        .iter()
        .find(|m| m.id.eq_ignore_ascii_case(normalized) || m.name == normalized)
    {
        return Some(model);
    }
    let terms = words(normalized);
    if terms.len() >= 2 {
        let matches = models
            .iter()
            .filter(|m| matches_alias(&m.id, &terms))
            .collect::<Vec<_>>();
        if matches.len() == 1 {
            return matches.first().copied();
        }
        if let Some(billed) = usage.and_then(Usage::generation_name) {
            let mut candidates = matches.iter().copied().filter(|m| m.name == billed);
            if let Some(model) = candidates.next().filter(|_| candidates.next().is_none()) {
                return Some(model);
            }
        }
        if !matches.is_empty() {
            let id = model_id(last?);
            return matches.into_iter().find(|m| m.id.eq_ignore_ascii_case(id));
        }
    }
    models
        .iter()
        .filter(|m| {
            normalized
                .strip_prefix(&m.id)
                .is_some_and(|s| s.starts_with('-'))
        })
        .max_by_key(|m| m.id.len())
}
