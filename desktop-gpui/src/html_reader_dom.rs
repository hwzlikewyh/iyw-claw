use super::*;
use html5ever::{parse_document, tendril::TendrilSink, Attribute};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

#[path = "html_reader_cover.rs"]
mod cover;
#[path = "html_reader_stylesheet.rs"]
mod stylesheet;
pub(super) use cover::Cover;
#[path = "html_reader_heading.rs"]
mod heading;
pub(in crate::html_document) use heading::early_title;
pub(super) use stylesheet::ReportStyle;
#[path = "html_reader_fields.rs"]
mod fields;
pub(super) use fields::Field;
#[path = "html_reader_blocks.rs"]
mod blocks;
use heading::section_number;
pub(super) use heading::Heading;
#[path = "html_reader_charts.rs"]
mod charts;
pub(super) use charts::{BarList, Chart};
#[path = "html_reader_table.rs"]
mod tables;
pub(super) use tables::{Column, ReportCell, ReportTable};

const MARKUP_LIMIT: usize = 8192;
const MAX_NESTING: usize = 80;
const MAX_TEXT_BYTES: usize = 512 * 1024;
const MAX_TITLE_CHARS: usize = 256;
const MAX_READER_PARTS: usize = 384;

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
    reader.content.report = reader.styles.report_style();
    (1..=MAX_READER_PARTS)
        .contains(&reader.content.parts.len())
        .then_some(reader.content)
}

#[derive(Default)]
struct Reader {
    content: Content,
    explicit: bool,
    html: String,
    images: usize,
    pixels: u64,
    text_bytes: usize,
    styles: blocks::Hints,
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

fn supported_attrs(attrs: &[Attribute], explicit: bool) -> bool {
    attrs.iter().all(|attr| {
        let key = attr.name.local.as_ref();
        // 自动阅读只接受无样式的正文。未知属性也可能影响浏览器布局或交互。
        if !explicit {
            return matches!(
                key,
                "lang" | "charset" | "name" | "content" | "title" | "alt" | "src" | "id"
            );
        }
        if key.starts_with("on") {
            return false;
        }
        match key {
            "hidden" | "contenteditable" | "http-equiv" | "srcset" | "usemap" => false,
            "rowspan" | "colspan" => &attr.value[..] == "1",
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
        if self.explicit && free && self.block(node, depth)? {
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
            "span" if self.explicit && matches!(blocks::class(node).as_str(), "tag" | "small") => {
                self.spaced_span(node, depth)
            }
            "title" => {
                let title = short_text(node);
                if !title.is_empty() && self.content.title.is_none() {
                    self.content.title = Some(title);
                }
                Some(())
            }
            "style" if self.explicit => self.styles.collect(node),
            "img" => self.image(node, free),
            "figcaption" if free => self.figure_label(node, depth),
            "br" | "hr" => {
                self.html.push_str(if name == "br" { "<br>" } else { "<hr>" });
                Some(())
            }
            "table" if free => self.table_section(node, depth),
            "table" => self.table(node, depth),
            "tfoot" => self.wrap(node, depth, "tbody"),
            "figure" | "main" | "section" | "article" | "header" | "footer" | "aside" | "div" | "p"
                if free && blocks::standalone_children(node) =>
            {
                self.children(node, depth, true)
            }
            "p" | "div" | "span" | "b" | "i" | "em" | "strong" | "s" | "u" | "mark" | "main" | "section"
            | "article" | "header" | "footer" | "aside" | "figure" | "figcaption" | "blockquote" | "code"
            | "pre" | "ul" | "ol" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "tbody" | "thead"
            | "tr" | "td" | "th" => self.wrap(node, depth, name),
            "a" if self.explicit => self.link(node, depth),
            "small" if self.explicit => self.spaced_span(node, depth),
            "dl" if self.explicit => self.children(node, depth, free),
            "dt" if self.explicit => self.wrap(node, depth, "strong"),
            "dd" if self.explicit => self.wrap(node, depth, "p"),
            _ => None,
        }
    }

    fn spaced_span(&mut self, node: &Handle, depth: usize) -> Option<()> {
        self.html.push(' ');
        self.wrap(node, depth, "span")
    }

    fn link(&mut self, node: &Handle, depth: usize) -> Option<()> {
        let NodeData::Element { attrs, .. } = &node.data else {
            return None;
        };
        let attrs = attrs.borrow();
        let Some(url) = attribute(&attrs, "href").and_then(web_link) else {
            return self.children(node, depth, false);
        };
        let href = url.as_str().replace('&', "&amp;").replace('"', "&quot;");
        self.charge(href.len())?;
        self.html.push_str(&format!("<a href=\"{href}\">"));
        self.children(node, depth, false)?;
        self.html.push_str("</a>");
        Some(())
    }

    fn table_section(&mut self, node: &Handle, depth: usize) -> Option<()> {
        self.flush();
        if self.explicit && self.card_table(node, depth)? {
            return Some(());
        }
        if let Some(table) = ReportTable::parse(node, &self.styles) {
            self.charge(table.bytes())?;
            self.content.parts.push(Section::Table(table));
        } else {
            self.table(node, depth)?;
            self.flush();
        }
        Some(())
    }

    // Kit 的表格只解析行和单元格，标题单独排在表格前，保留其中的强调和换行。
    fn table(&mut self, node: &Handle, depth: usize) -> Option<()> {
        for child in node.children.borrow().iter().filter(|c| tag(c) == "caption") {
            self.html.push_str("<p><strong>");
            self.children(child, depth + 1, false)?;
            self.html.push_str("</strong></p>");
        }
        self.wrap(node, depth, "table")
    }

    fn fields(&mut self, node: &Handle) -> Option<bool> {
        let Some(items) = fields::group(node, &self.styles) else {
            return Some(false);
        };
        self.charge(items.iter().map(Field::text_bytes).sum())?;
        self.flush();
        self.content.parts.push(Section::Fields(items));
        Some(true)
    }

    fn figure_label(&mut self, node: &Handle, depth: usize) -> Option<()> {
        self.flush();
        self.children(node, depth, false)?;
        if !self.html.trim().is_empty() {
            self.content.parts.push(Section::Styled(
                std::mem::take(&mut self.html),
                Paragraph::Caption,
            ));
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
        self.charge(text.len())?;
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
}

pub(super) fn web_link(href: &str) -> Option<url::Url> {
    let url = url::Url::parse(href).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}
