use super::*;

pub(super) fn model_label(model: &str, work: &Workspace, cx: &App) -> Div {
    let scope = work.selector_scope();
    let catalog = work.controls.catalogs.get(&scope.0);
    let matched = catalog.and_then(|c| {
        c.models
            .iter()
            .find(|m| m.id == model || m.name == model)
            .or_else(|| {
                c.models
                    .iter()
                    .filter(|m| {
                        model
                            .strip_prefix(&m.id)
                            .is_some_and(|s| s.starts_with('-'))
                    })
                    .max_by_key(|m| m.id.len())
            })
    });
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
