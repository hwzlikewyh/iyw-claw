use super::blocks::class;
use super::*;

// 首屏标题只读取已缓存的文件头，浏览器就绪后以实际文档标题为准。
pub(in crate::html_document) fn early_title(source: &Source) -> Option<String> {
    const HEADER_LIMIT: usize = 8192;
    let bytes = source.reader_bytes(READING_LIMIT)?;
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(HEADER_LIMIT)]);
    if !head
        .as_bytes()
        .windows(6)
        .any(|w| w.eq_ignore_ascii_case(b"<title"))
    {
        return None;
    }
    let doc = parse_document(RcDom::default(), Default::default()).one(head.as_ref());
    let mut current = doc.document;
    for name in ["html", "head", "title"] {
        let child = current
            .children
            .borrow()
            .iter()
            .find(|child| tag(child) == name)?
            .clone();
        current = child;
    }
    let title = short_text(&current);
    (!title.is_empty()).then_some(title)
}

pub(super) fn section_number(node: &Handle) -> bool {
    let NodeData::Element { attrs, .. } = &node.data else {
        return false;
    };
    if !supported_attrs(&attrs.borrow(), true)
        || !matches!(attribute(&attrs.borrow(), "class"), Some("num" | "no"))
    {
        return false;
    }
    if !node
        .children
        .borrow()
        .iter()
        .all(|c| matches!(c.data, NodeData::Text { .. }))
    {
        return false;
    }
    let text = short_text(node);
    !text.is_empty() && text.len() <= 3 && text.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) struct Heading {
    pub title: SharedString,
    pub label: SharedString,
    pub detail: SharedString,
    pub badge: SharedString,
    pub numbered: bool,
}

impl Heading {
    pub(super) fn parse(node: &Handle) -> Option<Self> {
        let title = short_text(node);
        if title.is_empty() || title.chars().count() >= MAX_TITLE_CHARS {
            return None;
        }
        let mut detail = String::new();
        let mut badge = String::new();
        let mut numbered = false;
        for child in node.children.borrow().iter() {
            if matches!(child.data, NodeData::Text { .. } | NodeData::Comment { .. }) {
                continue;
            }
            let NodeData::Element { attrs, .. } = &child.data else {
                return None;
            };
            if tag(child) != "span"
                || !supported_attrs(&attrs.borrow(), true)
                || child.children.borrow().iter().any(|n| !tag(n).is_empty())
            {
                return None;
            }
            match class(child).as_str() {
                "no" | "num" if badge.is_empty() && section_number(child) => {
                    badge = short_text(child);
                    numbered = true;
                }
                "en" if detail.is_empty() => detail = short_text(child),
                "tier" if badge.is_empty() => badge = short_text(child),
                _ => return None,
            }
        }
        if detail.is_empty() && badge.is_empty() {
            return None;
        }
        let label = if numbered {
            format!("{badge} {title} {detail}")
        } else {
            format!("{title} {detail} {badge}")
        };
        Some(Self {
            title: title.into(),
            label: label.trim().to_owned().into(),
            detail: detail.into(),
            badge: badge.into(),
            numbered,
        })
    }
}
