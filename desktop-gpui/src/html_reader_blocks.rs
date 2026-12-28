use super::*;

pub(super) use super::stylesheet::{property, Hints};
#[path = "html_reader_gallery.rs"]
mod gallery;

pub(super) fn class(node: &Handle) -> String {
    let NodeData::Element { attrs, .. } = &node.data else {
        return String::new();
    };
    attribute(&attrs.borrow(), "class")
        .unwrap_or_default()
        .trim()
        .to_owned()
}

pub(super) fn elements(node: &Handle) -> Option<Vec<Handle>> {
    let mut items = Vec::new();
    for child in node.children.borrow().iter() {
        match &child.data {
            NodeData::Text { contents } if contents.borrow().trim().is_empty() => {}
            NodeData::Comment { .. } => {}
            NodeData::Element { attrs, .. } if supported_attrs(&attrs.borrow(), true) => {
                items.push(child.clone());
            }
            _ => return None,
        }
    }
    Some(items)
}

impl Reader {
    pub(super) fn block(&mut self, node: &Handle, depth: usize) -> Option<bool> {
        if tag(node) == "h2" && self.heading(node)? {
            return Some(true);
        }
        let kind = class(node);
        if self.document_header(node, &kind, depth)? {
            return Some(true);
        }
        if tag(node) == "dl" {
            return self.definitions(node);
        }
        if let Some(style) = paragraph(tag(node), &kind) {
            if matches!(style, Paragraph::Card) && contains_media(node)
                || tag(node) == "p" && standalone_children(node)
            {
                return Some(false);
            }
            self.flush();
            self.children(node, depth, false)?;
            let html = std::mem::take(&mut self.html);
            if !html.trim().is_empty() {
                self.content.parts.push(Section::Styled(html, style));
            }
            return Some(true);
        }
        if tag(node) != "div" {
            return Some(false);
        }
        if self.media_block(node, depth)? {
            return Some(true);
        }
        if let Some(group) = BarList::parse(node, &kind, &self.styles) {
            self.charge(group.bytes())?;
            self.flush();
            self.content.parts.push(Section::Bars(group));
            return Some(true);
        }
        if kind != "chart" {
            return self.fields(node);
        }
        let chart = Chart::parse(node, &self.styles)?;
        self.charge(chart.bytes())?;
        self.flush();
        self.content.parts.push(Section::Chart(chart));
        Some(true)
    }

    fn document_header(&mut self, node: &Handle, kind: &str, depth: usize) -> Option<bool> {
        if tag(node) == "section" && kind.split_ascii_whitespace().any(|s| s == "page") {
            self.styles.wrapped = true;
            if kind.split_ascii_whitespace().any(|s| s == "cover") && self.cover(node, depth)? {
                return Some(true);
            }
        }
        if tag(node) == "div" && kind == "cv-rule" && node.children.borrow().is_empty() {
            self.flush();
            self.content.parts.push(Section::HeaderRule);
            return Some(true);
        }
        if tag(node) == "div" && kind.split_ascii_whitespace().any(|s| s == "wrap") {
            self.styles.wrapped = true;
        }
        if tag(node) == "header" && self.styles.wrapped && self.styles.report.is_some() {
            self.children(node, depth, true)?;
            self.flush();
            self.content.parts.push(Section::HeaderRule);
            return Some(true);
        }
        Some(false)
    }

    fn definitions(&mut self, node: &Handle) -> Option<bool> {
        let Some(fields) = fields::definitions(node) else {
            return Some(false);
        };
        self.charge(fields.iter().map(Field::text_bytes).sum())?;
        self.flush();
        self.content.parts.push(Section::Fields(fields));
        Some(true)
    }

    fn heading(&mut self, node: &Handle) -> Option<bool> {
        let Some(heading) = Heading::parse(node) else {
            return Some(false);
        };
        self.charge(heading.label.len())?;
        self.flush();
        self.content.parts.push(Section::Heading(heading));
        Some(true)
    }

    pub(super) fn charge(&mut self, count: usize) -> Option<()> {
        self.text_bytes += count;
        (self.text_bytes <= MAX_TEXT_BYTES).then_some(())
    }
}

fn paragraph(name: &str, kind: &str) -> Option<Paragraph> {
    match (name, kind) {
        ("h1", _) => Some(Paragraph::Title),
        ("h2", _) => Some(Paragraph::Subheading(2)),
        ("h3", _) => Some(Paragraph::Subheading(3)),
        ("h4", _) => Some(Paragraph::Subheading(4)),
        ("div", "eyebrow" | "kicker" | "cv-kicker") => Some(Paragraph::Eyebrow),
        ("div", "callout") => Some(Paragraph::Callout),
        ("div", "card") => Some(Paragraph::Card),
        ("div", "meta" | "cv-meta") => Some(Paragraph::Meta),
        ("p", "mut" | "small" | "muted small") => Some(Paragraph::Note),
        ("p", "lead" | "cv-sub") => Some(Paragraph::Lead),
        ("p", "sub") => Some(Paragraph::Subtitle),
        ("p", _) => Some(Paragraph::Body),
        _ => None,
    }
}

fn contains_media(node: &Handle) -> bool {
    node.children
        .borrow()
        .iter()
        .any(|child| tag(child) == "img" || child.children.borrow().iter().any(|item| tag(item) == "img"))
}

pub(super) fn standalone_children(node: &Handle) -> bool {
    node.children.borrow().iter().all(|child| match &child.data {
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
                | "dl"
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

impl Reader {
    pub(super) fn image(&mut self, node: &Handle, free: bool) -> Option<()> {
        let image = self.figure(node)?;
        if free {
            self.flush();
            self.content
                .parts
                .push(Section::Pictures(vec![(image, String::new())]));
        } else {
            let key = format!("iyw-reader://image/{}", self.images);
            self.html.push_str(&format!("<img src=\"{key}\">"));
            self.content.images.insert(key, image.source);
        }
        Some(())
    }

    fn figure(&mut self, node: &Handle) -> Option<Figure> {
        let NodeData::Element { attrs, .. } = &node.data else {
            return None;
        };
        let attrs = attrs.borrow();
        if self.images >= IMAGE_LIMIT || !supported_attrs(&attrs, self.explicit) {
            return None;
        }
        let mut image = inline_image(attribute(&attrs, "src")?, &mut self.pixels)?;
        self.images += 1;
        if let Some(alt) = attribute(&attrs, "alt") {
            image.alt = alt.trim().chars().take(MAX_TITLE_CHARS).collect();
        }
        Some(image)
    }
}
