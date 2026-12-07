use super::*;

pub(super) fn model_label(
    (model, last_model): (&str, Option<&str>),
    work: &Workspace,
    cx: &App,
) -> Div {
    let scope = work.selector_scope();
    let catalog = work.controls.catalogs.get(&scope.0);
    let matched = catalog.and_then(|c| resolve_model(&c.models, model, last_model));
    let name = matched.map_or(model, |m| m.name.as_str()).to_owned();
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
        .child(name)
}

// 与原前端 TurnModelLabel 保持一致：简称有多个候选时，只使用最近回复保存的模型 ID 消歧。
fn resolve_model<'a>(
    models: &'a [crate::selector_data::Model],
    value: &str,
    last: Option<&str>,
) -> Option<&'a crate::selector_data::Model> {
    let normalized = value
        .trim()
        .strip_prefix("iyw-claw/")
        .unwrap_or(value.trim());
    if let Some(model) = models
        .iter()
        .find(|m| m.id.eq_ignore_ascii_case(normalized) || m.name == value)
    {
        return Some(model);
    }
    let words = |s: &str| {
        s.to_ascii_lowercase()
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let terms = words(value);
    if terms.len() >= 2 {
        let matches = models
            .iter()
            .filter(|m| {
                let mut next = 0;
                for word in words(&m.id) {
                    if terms.get(next) == Some(&word) {
                        next += 1;
                    }
                }
                next == terms.len()
            })
            .collect::<Vec<_>>();
        if matches.len() == 1 {
            return matches.first().copied();
        }
        if let Some(id) = last {
            if let Some(model) = matches.into_iter().find(|m| {
                m.id.eq_ignore_ascii_case(id.strip_prefix("iyw-claw/").unwrap_or(id))
            }) {
                return Some(model);
            }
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
