use gpui_kit::{
    assets::IconName,
    component::{h_flex, tooltip::Tooltip},
    *,
};

#[derive(Clone, PartialEq)]
pub(crate) struct Resource {
    pub name: String,
    pub uri: String,
}

pub(super) fn knowledge(uri: &str) -> bool {
    let uri = uri.to_ascii_lowercase();
    let Some(path) = uri.strip_prefix("iyw-knowledge://source/") else {
        return false;
    };
    let parts: Vec<_> = path.split('/').collect();
    parts.len() == 5
        && parts[0].len() == 64
        && parts[0].bytes().all(|c| c.is_ascii_hexdigit())
        && matches!(parts[1], "0" | "1")
        && matches!(parts[2], "file" | "folder")
        && parts[3..]
            .iter()
            .all(|s| !s.is_empty() && s.len() <= 128 && s.bytes().all(|c| c.is_ascii_digit()))
}

pub(crate) fn collect<'a>(
    source: &'a str,
    resources: &mut Vec<Resource>,
) -> std::borrow::Cow<'a, str> {
    if !source.contains("://") {
        return std::borrow::Cow::Borrowed(source);
    }
    let mut output = String::new();
    let mut rest = source;
    while !rest.is_empty() {
        let at_line_start =
            rest.len() == source.len() || source[..source.len() - rest.len()].ends_with('\n');
        if let Some((resource, used)) = at_line_start
            .then(|| serialized(rest))
            .flatten()
            .or_else(|| markdown(rest))
        {
            if !resources.contains(&resource) {
                resources.push(resource);
            }
            rest = &rest[used..];
        } else {
            let end = rest.find('\n').map_or(rest.len(), |i| i + 1);
            let line = &rest[..end];
            // 逐个扫描链接，保留无法识别的普通 Markdown。
            let mut cursor = 0;
            while cursor < line.len() {
                if let Some((resource, used)) = markdown(&line[cursor..]) {
                    if !resources.contains(&resource) {
                        resources.push(resource);
                    }
                    cursor += used;
                } else {
                    let ch = line[cursor..].chars().next().unwrap();
                    output.push(ch);
                    cursor += ch.len_utf8();
                }
            }
            rest = &rest[end..];
        }
    }
    std::borrow::Cow::Owned(output)
}

fn serialized(source: &str) -> Option<(Resource, usize)> {
    let (name, rest) = source
        .strip_prefix("Referenced resource: ")?
        .split_once('\n')?;
    let uri_line = rest.strip_prefix("URI: ")?.split('\n').next()?;
    let uri = uri_line.trim_end();
    if !uri.starts_with("iyw-knowledge://source/") || !knowledge(uri) {
        return None;
    }
    let mut used =
        source.len() - rest.len() + "URI: ".len() + uri_line.trim_end_matches('\r').len();
    let suffix = &source[used..];
    if let Some(description) = suffix
        .strip_prefix("\r\n")
        .or_else(|| suffix.strip_prefix('\n'))
        .filter(|s| s.starts_with("User-attached knowledge source for this message."))
    {
        used += suffix.len() - description.len()
            + description.split('\n').next()?.trim_end_matches('\r').len();
    }
    Some((
        Resource {
            name: name.trim().into(),
            uri: uri.into(),
        },
        used,
    ))
}

fn markdown(source: &str) -> Option<(Resource, usize)> {
    let (name, uri, used) = super::link::span(source)?;
    knowledge(uri).then(|| {
        (
            Resource {
                name,
                uri: uri.into(),
            },
            used,
        )
    })
}

pub(crate) fn view(resources: &[Resource], w: &Window, cx: &App) -> Div {
    let colors = crate::appearance::Colors::get(cx);
    h_flex()
        .flex_wrap()
        .justify_end()
        .gap(px(6.))
        .children(resources.iter().enumerate().map(|(index, resource)| {
            let label = resource.name.clone();
            let is_knowledge = knowledge(&resource.uri);
            let tint: Hsla = rgb(if colors.dark { 0xc4b5fd } else { 0x6d28d9 }).into();
            h_flex()
                .id(("user-resource", index))
                .role(Role::Image)
                .aria_label(format!(
                    "{}：{label}",
                    if is_knowledge { "知识库" } else { "附件" }
                ))
                .min_w_0()
                .max_w_full()
                .gap(px(6.))
                .px_2()
                .py_1()
                .rounded(px(6.))
                .border_1()
                .border_color(if is_knowledge {
                    tint.opacity(0.25)
                } else {
                    colors.border
                })
                .bg(if is_knowledge {
                    tint.opacity(0.1)
                } else {
                    colors.muted.opacity(0.4)
                })
                .text_xs()
                .text_color(if is_knowledge { tint } else { colors.muted_fg })
                .child(crate::plugin_presentation::icon(
                    None,
                    if is_knowledge {
                        IconName::BookOpen
                    } else {
                        IconName::FileSearch
                    },
                    w.rem_size() * 0.875,
                    cx,
                ))
                .child(
                    div()
                        .min_w_0()
                        .max_w(w.rem_size() * 14.)
                        .truncate()
                        .child(label.clone()),
                )
                .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
        }))
}
