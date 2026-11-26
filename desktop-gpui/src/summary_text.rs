use markdown::{mdast::Node, to_mdast, ParseOptions};

const TEXT_SEGMENT_LENGTH: usize = 900;
const SUMMARY_LENGTH: usize = 480;

pub fn segments(text: &str) -> Vec<&str> {
    if text.len() <= TEXT_SEGMENT_LENGTH || text.contains('<') || text.contains(":::") {
        return vec![text];
    }
    if text.encode_utf16().count() <= TEXT_SEGMENT_LENGTH {
        return vec![text];
    }
    let Ok(Node::Root(root)) = to_mdast(text, &ParseOptions::default()) else {
        return vec![text];
    };
    if root
        .children
        .iter()
        .any(|node| matches!(node, Node::Definition(_)))
    {
        return vec![text];
    }
    let mut groups = Vec::new();
    let mut start = 0;
    let mut last = 0;
    let mut length = 0;
    for node in root
        .children
        .iter()
        .take(root.children.len().saturating_sub(1))
    {
        let Some(pos) = node.position() else { continue };
        let end = pos.end.offset;
        length += text[last..end].encode_utf16().count();
        last = end;
        if length >= TEXT_SEGMENT_LENGTH && !matches!(node, Node::Heading(_)) {
            groups.push(&text[start..end]);
            start = end;
            length = 0;
        }
    }
    groups.push(&text[start..]);
    groups
}

pub fn first_line(text: &str) -> String {
    let fragment = text.chars().take(SUMMARY_LENGTH).collect::<String>();
    let mut result = String::new();
    if let Ok(Node::Root(root)) = to_mdast(fragment.trim(), &ParseOptions::default()) {
        if let Some(first) = root.children.first() {
            collect(first, &mut result);
        }
    }
    let summary = if result.trim().is_empty() {
        &fragment
    } else {
        &result
    };
    summary.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn collect(node: &Node, output: &mut String) {
    match node {
        Node::Text(t) => output.push_str(&t.value),
        Node::InlineCode(t) => output.push_str(&t.value),
        Node::Image(t) => output.push_str(&t.alt),
        Node::ImageReference(t) => output.push_str(&t.alt),
        _ => {
            if let Some(nodes) = node.children() {
                for child in nodes {
                    collect(child, output);
                }
            }
        }
    }
}
