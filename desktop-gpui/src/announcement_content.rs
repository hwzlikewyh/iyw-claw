use super::AnnouncementItem;
use gpui_kit::SharedString;
use html5ever::{parse_document, tendril::TendrilSink};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

pub(super) struct Notice {
    pub id: String,
    pub title: SharedString,
    pub summary: SharedString,
    pub body: SharedString,
    pub html: bool,
    pub level: String,
}

impl From<AnnouncementItem> for Notice {
    fn from(item: AnnouncementItem) -> Self {
        let html = item.content_format == "html";
        let body = if html {
            clean(&item.content)
        } else {
            item.content
        };
        Self {
            id: item.id,
            title: item.title.into(),
            summary: item.summary.into(),
            body: body.into(),
            html,
            level: item.level,
        }
    }
}

fn clean(input: &str) -> String {
    let document = parse_document(RcDom::default(), Default::default()).one(input);
    let mut out = String::with_capacity(input.len());
    append(&document.document, &mut out, 0);
    out
}

fn append(node: &Handle, out: &mut String, depth: usize) {
    const MAX_DEPTH: usize = 64;
    if depth > MAX_DEPTH {
        return;
    }
    let tag = match &node.data {
        NodeData::Document => None,
        NodeData::Text { contents } => return escape(&contents.borrow(), out),
        NodeData::Element { name, attrs, .. } => {
            let tag = name.local.as_ref();
            if matches!(
                tag,
                "head" | "script" | "style" | "iframe" | "object" | "template" | "svg"
            ) {
                return;
            }
            if allowed(tag) {
                opening_tag(out, tag, &attrs.borrow());
                Some(tag)
            } else {
                None
            }
        }
        _ => return,
    };
    for child in node.children.borrow().iter() {
        append(child, out, depth + 1);
    }
    if let Some(tag) = tag.filter(|tag| !matches!(*tag, "br" | "hr" | "img")) {
        out.push_str("</");
        out.push_str(tag);
        out.push('>');
    }
}

fn opening_tag(out: &mut String, tag: &str, attrs: &[html5ever::Attribute]) {
    out.push('<');
    out.push_str(tag);
    for attribute in attrs {
        let key = attribute.name.local.as_ref();
        let value = attribute.value.trim();
        if attribute.name.prefix.is_none() && keep(tag, key, value) {
            out.push(' ');
            out.push_str(key);
            out.push_str("=\"");
            escape(value, out);
            out.push('"');
        }
    }
    out.push('>');
}

fn escape(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

fn allowed(tag: &str) -> bool {
    matches!(
        tag,
        "a" | "strong"
            | "b"
            | "i"
            | "em"
            | "u"
            | "s"
            | "del"
            | "p"
            | "br"
            | "hr"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "ul"
            | "ol"
            | "li"
            | "blockquote"
            | "pre"
            | "code"
            | "span"
            | "div"
            | "img"
            | "table"
            | "thead"
            | "tbody"
            | "tr"
            | "td"
            | "th"
    )
}

fn keep(tag: &str, key: &str, value: &str) -> bool {
    match (tag, key) {
        ("a", "href") | ("img", "src") => web_url(value),
        ("img", "alt") | ("img" | "a", "title") => true,
        ("td" | "th", "colspan" | "rowspan") | ("img", "width" | "height") => {
            value.parse::<u16>().is_ok_and(|n| n > 0)
        }
        _ => false,
    }
}

pub(super) fn web_url(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|u| matches!(u.scheme(), "https" | "http") && u.has_host())
}
