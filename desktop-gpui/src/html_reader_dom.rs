use super::*;
use html5ever::{parse_document, tendril::TendrilSink, Attribute};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

#[path = "html_reader_fields.rs"]
mod fields;
pub(super) use fields::Field;

const MARKUP_LIMIT: usize = 8192;
const MAX_NESTING: usize = 80;
const MAX_TEXT_BYTES: usize = 512 * 1024;
const MAX_TITLE_CHARS: usize = 256;

pub(super) fn article(html: &str, explicit: bool) -> Option<Content> {
    if html.matches('<').take(MARKUP_LIMIT + 1).count() > MARKUP_LIMIT {
        return None;
    }
    let dom = parse_document(RcDom::default(), Default::default()).one(html);
    let mut reader = Reader {
        explicit,
        ..Default::default()
    };
    reader.children(&dom.document, 0, true)?;
    reader.flush();
    (!reader.content.parts.is_empty()).then_some(reader.content)
}

#[derive(Default)]
struct Reader {
    content: Content,
    explicit: bool,
    html: String,
    images: usize,
    pixels: u64,
    text_bytes: usize,
}

fn tag(node: &Handle) -> &str {
    match &node.data {
        NodeData::Element { name, .. } => name.local.as_ref(),
        _ => "",
    }
}

fn attribute<'a>(attrs: &'a [Attribute], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|a| a.name.local.as_ref() == key)
        .map(|a| a.value.as_ref())
}

fn short_text(node: &Handle) -> String {
    let mut result = String::new();
    for child in node.children.borrow().iter() {
        if let NodeData::Text { contents } = &child.data {
            result.extend(contents.borrow().chars().take(MAX_TITLE_CHARS));
        }
    }
    result.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn section_number(node: &Handle) -> bool {
    let NodeData::Element { attrs, .. } = &node.data else {
        return false;
    };
    if attribute(&attrs.borrow(), "class") != Some("num") {
        return false;
    }
    let text = short_text(node);
    !text.is_empty() && text.len() <= 3 && text.bytes().all(|b| b.is_ascii_digit())
}

fn supported_attrs(attrs: &[Attribute], explicit: bool) -> bool {
    attrs.iter().all(|attr| {
        let key = attr.name.local.as_ref();
        if key.starts_with("on") {
            return false;
        }
        match key {
            "hidden" | "contenteditable" | "http-equiv" | "srcset" | "usemap" => false,
            "rowspan" | "colspan" => &attr.value[..] == "1",
            "style" | "class" | "href" | "align" | "width" | "height" | "dir" | "bgcolor"
            | "border" | "color" | "reversed" | "start" | "type" => explicit,
            _ => true,
        }
    })
}

impl Reader {
    fn children(&mut self, node: &Handle, depth: usize, free: bool) -> Option<()> {
        if depth > MAX_NESTING {
            return None;
        }
        for child in node.children.borrow().iter() {
            match &child.data {
                NodeData::Text { contents } => self.text(&contents.borrow())?,
                NodeData::Element { attrs, .. } => {
                    if !supported_attrs(&attrs.borrow(), self.explicit) {
                        return None;
                    }
                    self.element(child, depth + 1, free)?;
                }
                _ => {}
            }
        }
        Some(())
    }

    fn element(&mut self, node: &Handle, depth: usize, free: bool) -> Option<()> {
        let name = tag(node);
        if self.explicit && free && name == "div" && self.fields(node)? {
            return Some(());
        }
        match name {
            "html" | "head" | "body" => self.children(node, depth, free),
            "meta" | "caption" => Some(()),
            "span" if self.explicit && section_number(node) => {
                self.wrap(node, depth, "span")?;
                self.html.push(' ');
                Some(())
            }
            "title" => {
                let title = short_text(node);
                if !title.is_empty() && self.content.title.is_none() {
                    self.content.title = Some(title);
                }
                Some(())
            }
            "style" if self.explicit => Some(()),
            "img" => self.image(node, free),
            "figcaption" if free => self.figure_label(node, depth),
            "br" | "hr" => {
                self.html
                    .push_str(if name == "br" { "<br>" } else { "<hr>" });
                Some(())
            }
            "table" => self.table(node, depth),
            "tfoot" => self.wrap(node, depth, "tbody"),
            "figure" | "main" | "section" | "article" | "header" | "footer" | "aside" | "div"
            | "p"
                if free && standalone_children(node) =>
            {
                self.children(node, depth, true)
            }
            "p" | "div" | "span" | "b" | "i" | "em" | "strong" | "s" | "u" | "mark" | "main"
            | "section" | "article" | "header" | "footer" | "aside" | "figure" | "figcaption"
            | "blockquote" | "code" | "pre" | "ul" | "ol" | "li" | "h1" | "h2" | "h3" | "h4"
            | "h5" | "h6" | "tbody" | "thead" | "tr" | "td" | "th" => self.wrap(node, depth, name),
            "a" if self.explicit => self.children(node, depth, false),
            _ => None,
        }
    }

    // Kit 的表格只解析行和单元格，标题单独排在表格前，保留其中的强调和换行。
    fn table(&mut self, node: &Handle, depth: usize) -> Option<()> {
        for child in node
            .children
            .borrow()
            .iter()
            .filter(|c| tag(c) == "caption")
        {
            self.html.push_str("<p><strong>");
            self.children(child, depth + 1, false)?;
            self.html.push_str("</strong></p>");
        }
        self.wrap(node, depth, "table")
    }

    fn fields(&mut self, node: &Handle) -> Option<bool> {
        let Some(items) = fields::group(node) else {
            return Some(false);
        };
        self.text_bytes += items.iter().map(Field::text_bytes).sum::<usize>();
        if self.text_bytes > MAX_TEXT_BYTES {
            return None;
        }
        self.flush();
        self.content.parts.push(Section::Fields(items));
        Some(true)
    }

    fn figure_label(&mut self, node: &Handle, depth: usize) -> Option<()> {
        self.flush();
        self.children(node, depth, false)?;
        if !self.html.trim().is_empty() {
            self.content
                .parts
                .push(Section::Caption(std::mem::take(&mut self.html)));
        }
        Some(())
    }

    fn wrap(&mut self, node: &Handle, depth: usize, name: &str) -> Option<()> {
        self.html.push('<');
        self.html.push_str(name);
        self.html.push('>');
        let start = self.html.len();
        self.children(node, depth, false)?;
        // Kit 忽略空单元格，保留一个零宽字符可以避免同一行的后续列错位。
        if matches!(name, "td" | "th") && self.html[start..].trim().is_empty() {
            self.html.push('\u{200b}');
        }
        self.html.push_str("</");
        self.html.push_str(name);
        self.html.push('>');
        Some(())
    }

    fn text(&mut self, text: &str) -> Option<()> {
        self.text_bytes += text.len();
        if self.text_bytes > MAX_TEXT_BYTES {
            return None;
        }
        for ch in text.chars() {
            match ch {
                '&' => self.html.push_str("&amp;"),
                '<' => self.html.push_str("&lt;"),
                '>' => self.html.push_str("&gt;"),
                _ => self.html.push(ch),
            }
        }
        Some(())
    }

    fn flush(&mut self) {
        if !self.html.trim().is_empty() {
            self.content
                .parts
                .push(Section::Html(std::mem::take(&mut self.html)));
        }
        self.html.clear();
    }

    fn image(&mut self, node: &Handle, free: bool) -> Option<()> {
        let NodeData::Element { attrs, .. } = &node.data else {
            return None;
        };
        let attrs = attrs.borrow();
        if self.images >= IMAGE_LIMIT {
            return None;
        }
        let mut image = inline_image(attribute(&attrs, "src")?, &mut self.pixels)?;
        self.images += 1;
        if free {
            let alt = attribute(&attrs, "alt").unwrap_or("").trim();
            if !alt.is_empty() {
                image.alt = alt.chars().take(MAX_TITLE_CHARS).collect();
            }
            self.flush();
            self.content.parts.push(Section::Picture(image));
        } else {
            let key = format!("iyw-reader://image/{}", self.images);
            self.html.push_str(&format!("<img src=\"{key}\">"));
            self.content.images.insert(key, image.source);
        }
        Some(())
    }
}

// 仅拆开独立的块级插图，避免切断表格、列表、代码或行内文字。
fn standalone_children(node: &Handle) -> bool {
    node.children
        .borrow()
        .iter()
        .all(|child| match &child.data {
            NodeData::Text { contents } => contents.borrow().trim().is_empty(),
            NodeData::Element { .. } => matches!(
                tag(child),
                "header"
                    | "footer"
                    | "aside"
                    | "section"
                    | "main"
                    | "div"
                    | "article"
                    | "p"
                    | "ul"
                    | "ol"
                    | "table"
                    | "figure"
                    | "figcaption"
                    | "img"
                    | "blockquote"
                    | "pre"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "hr"
            ),
            _ => true,
        })
}
