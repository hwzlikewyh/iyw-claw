use super::{badge, parse, Reference};
use gpui_kit::{
    base::{SelectableText, TextSelectionHandle},
    component::{h_flex, v_flex},
    *,
};

struct Message {
    plugins: Vec<Reference>,
    lines: Vec<Vec<Span>>,
    selection: TextSelectionHandle,
}

enum Span {
    Text(SharedString),
    Badge(Reference),
}

pub(crate) fn view(
    source: &str,
    (key, owner): (SharedString, WeakEntity<crate::workspace::Workspace>),
    w: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let state = w.use_keyed_state(
        SharedString::from(format!("user-refs:{key}")),
        cx,
        |_, cx| Message::read(source, cx),
    );
    let message = state.read(cx).as_ref()?;
    let mut body = v_flex().min_w_0().max_w_full().items_start();
    if !message.plugins.is_empty() {
        body = body.child(h_flex().flex_wrap().gap_1().children(
            message.plugins.iter().enumerate().map(|(id, p)| badge::element((p, &owner), id, w, cx))
        ));
        if !message.lines.is_empty() {
            body = body.child(div().h_1());
        }
    }
    let mut order = message.plugins.len();
    for line in &message.lines {
        let mut row = h_flex()
            .flex_wrap()
            .items_center()
            .min_w_0()
            .max_w_full()
            .min_h(w.rem_size() * 1.3125)
            .text_sm()
            .line_height(relative(1.5));
        for span in line {
            let id = order;
            order += 1;
            row = match span {
                Span::Badge(reference) => row.child(badge::element((reference, &owner), id, w, cx)),
                Span::Text(text) if text.contains("](") || text.contains("://") => {
                    let body = gpui_kit::component::text::TextView::markdown(
                        SharedString::from(format!("{key}:span:{id}")), text.clone(),
                    ).selectable(true);
                    row.child(crate::message_links::attach(body, owner.clone()))
                }
                Span::Text(text) => row.child(
                    div().min_w_0().max_w_full().child(
                        SelectableText::with_handle(
                            ("user-reference-text", id),
                            message.selection.clone(),
                            text.clone(),
                        )
                        .document_order(id as u64),
                    ),
                ),
            };
        }
        body = body.child(row);
    }
    Some(body.into_any_element())
}

impl Message {
    fn read(source: &str, cx: &mut App) -> Option<Self> {
        let refs = parse(source);
        if refs.is_empty() {
            return None;
        }
        let mut refs = refs.into_iter().peekable();
        let mut plugins = Vec::new();
        let mut cursor = 0;
        while let Some(plugin) = refs.next_if(|r|
            r.kind == "plugin" && source[cursor..r.range.start].trim().is_empty()
        ) {
            cursor = source.len() - source[plugin.range.end..].trim_start().len();
            plugins.push(plugin);
        }
        let mut lines = vec![Vec::new()];
        let mut copy = String::new();
        for p in &plugins {
            copy.push_str(&p.label);
            copy.push('\n');
        }
        for reference in refs {
            push_text(
                &mut lines,
                &source[cursor..reference.range.start],
                &mut copy,
            );
            cursor = reference.range.end;
            copy.push_str(&reference.label);
            lines.last_mut()?.push(Span::Badge(reference));
        }
        push_text(&mut lines, &source[cursor..], &mut copy);
        if lines.len() == 1 && lines[0].is_empty() {
            lines.clear();
        }
        Some(Self {
            plugins,
            lines,
            selection: TextSelectionHandle::new(copy, cx),
        })
    }
}

fn push_text(lines: &mut Vec<Vec<Span>>, text: &str, copy: &mut String) {
    copy.push_str(text);
    for (i, line) in text.split('\n').enumerate() {
        if i != 0 {
            lines.push(Vec::new());
        }
        let line = line.trim_end_matches('\r');
        if !line.is_empty() {
            lines
                .last_mut()
                .expect("current message line")
                .push(Span::Text(line.to_owned().into()));
        }
    }
}
