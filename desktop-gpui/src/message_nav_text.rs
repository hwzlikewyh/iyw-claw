use gpui_kit::{component::ActiveTheme, *};

/// GPUI 对显式换行分别排版。把自然换行与显式换行计入同一个预览行数。
pub(super) fn excerpt(
    text: &str,
    (width, limit, weight): (Pixels, usize, FontWeight),
    w: &Window,
    cx: &App,
) -> String {
    let text = text.trim();
    let mut font = font(cx.theme().font_family.clone());
    font.weight = weight;
    let run = TextRun {
        len: text.len(),
        font,
        color: cx.theme().foreground,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = w.rem_size() * 0.875;
    let system = w.text_system();
    let Ok(paragraphs) = system.shape_text(
        text.to_owned().into(),
        size,
        std::slice::from_ref(&run),
        Some(width),
        None,
    ) else {
        return text.to_owned();
    };
    let mut lines = Vec::new();
    for paragraph in &paragraphs {
        let mut start = 0;
        for end in paragraph
            .wrap_boundaries()
            .iter()
            .map(|boundary| {
                paragraph.unwrapped_layout.runs[boundary.run_ix].glyphs[boundary.glyph_ix].index
            })
            .chain(std::iter::once(paragraph.text.len()))
        {
            if lines.len() == limit {
                let last = lines.last_mut().expect("positive line limit");
                append_ellipsis(last, width, size, &run, w);
                return lines.join("\n");
            }
            lines.push(paragraph.text[start..end].trim_end().to_owned());
            start = end;
        }
    }
    lines.join("\n")
}
fn append_ellipsis(line: &mut String, width: Pixels, size: Pixels, style: &TextRun, w: &Window) {
    loop {
        line.push('…');
        let run = TextRun {
            len: line.len(),
            ..style.clone()
        };
        let shaped = w
            .text_system()
            .shape_line(line.clone().into(), size, &[run], None);
        if shaped.width <= width || line.len() == '…'.len_utf8() {
            return;
        }
        line.pop();
        line.pop();
    }
}
