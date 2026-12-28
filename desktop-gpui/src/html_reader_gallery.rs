use super::*;

fn illustrated(node: &Handle) -> Option<(Handle, Handle)> {
    if !matches!(tag(node), "figure" | "div") {
        return None;
    }
    let parts = elements(node)?;
    let [media, caption] = parts.as_slice() else {
        return None;
    };
    if !matches!(tag(caption), "figcaption" | "div" | "p" | "span") {
        return None;
    }
    if tag(media) == "img" {
        return Some((media.clone(), caption.clone()));
    }
    if tag(media) != "div" {
        return None;
    }
    let group = elements(media)?;
    let [img] = group.as_slice() else { return None };
    (tag(img) == "img").then(|| (img.clone(), caption.clone()))
}

fn card(cell: &Handle) -> Option<(Handle, Handle)> {
    if tag(cell) != "td" {
        return None;
    }
    let inner = elements(cell)?;
    let [card] = inner.as_slice() else { return None };
    if tag(card) != "div" || class(card) != "card" {
        return None;
    }
    illustrated(card)
}

fn table_rows(node: &Handle) -> Option<Vec<Vec<(Handle, Handle)>>> {
    let groups = elements(node)?;
    let [body] = groups.as_slice() else { return None };
    if tag(body) != "tbody" {
        return None;
    }
    let rows = elements(body)?;
    if rows.is_empty() || rows.len() > IMAGE_LIMIT {
        return None;
    }
    rows.iter()
        .map(|row| {
            let cells = elements(row)?;
            if tag(row) != "tr" || !(1..=6).contains(&cells.len()) {
                return None;
            }
            cells.iter().map(card).collect()
        })
        .collect()
}

impl Reader {
    // 纯排版表由多张图文卡组成，按行虚拟化。普通数据表仍由表格组件呈现。
    pub(in crate::html_document::reader::dom) fn card_table(
        &mut self,
        node: &Handle,
        depth: usize,
    ) -> Option<bool> {
        let Some(rows) = table_rows(node) else {
            return Some(false);
        };
        for row in rows {
            self.gallery(&row, (row.len(), None), depth + 4)?;
        }
        Some(true)
    }

    pub(super) fn media_block(&mut self, node: &Handle, depth: usize) -> Option<bool> {
        if let Some(cols) = self.styles.grid(node) {
            let Some(items) = elements(node) else {
                return Some(false);
            };
            let rows = (1..=IMAGE_LIMIT)
                .contains(&items.len())
                .then(|| items.iter().map(illustrated).collect::<Option<Vec<_>>>())
                .flatten();
            if let Some(rows) = rows {
                let key = class(node);
                let aspect = self
                    .styles
                    .aspect
                    .get(&key)
                    .or_else(|| self.styles.aspect.get(key.split_ascii_whitespace().next()?))
                    .copied();
                self.gallery(&rows, (cols, aspect), depth + 1)?;
                return Some(true);
            }
        }
        if !node.children.borrow().iter().any(|n| tag(n) == "img") {
            return Some(false);
        }
        let Some(pair) = illustrated(node) else {
            return Some(false);
        };
        self.gallery(&[pair], (1, None), depth)?;
        Some(true)
    }

    pub(super) fn gallery(
        &mut self,
        rows: &[(Handle, Handle)],
        (columns, aspect): (usize, Option<f32>),
        depth: usize,
    ) -> Option<()> {
        self.flush();
        for row in rows.chunks(columns) {
            let mut cells = Vec::with_capacity(row.len());
            for (img, caption) in row {
                let mut image = self.figure(img)?;
                image.card = class(caption) == "body";
                image.aspect = aspect;
                self.children(caption, depth + 2, false)?;
                let mut text = std::mem::take(&mut self.html);
                if matches!(class(caption).as_str(), "t" | "tt") {
                    text = text.replace("</b><span>", "</b> <span>");
                }
                cells.push((image, text));
            }
            self.content.parts.push(Section::Pictures(cells));
        }
        Some(())
    }
}
