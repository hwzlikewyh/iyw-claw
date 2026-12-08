use super::*;
pub(super) fn details(
    tool: &Value,
    input: &Value,
    cmd: Option<&Value>,
    (w, cx): (&mut Window, &mut App),
) -> Div {
    let mut lines = Vec::new();
    let command = cmd.and_then(|value| {
        value.as_str().map(str::to_owned).or_else(|| {
            value.as_array().map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
        })
    });
    for keys in [
        &["explanation"][..],
        &["mode_id", "modeId", "target_mode", "targetMode"],
        &["url"],
        &["query"],
        &["prompt"],
    ] {
        if let Some(v) = pick(input, keys).or_else(|| pick(tool, keys)) {
            lines.push(v.to_owned());
        }
    }
    for k in ["plan", "steps", "allowedPrompts", "allowed_prompts"] {
        match &input[k] {
            Value::String(s) => lines.push(s.clone()),
            Value::Array(items) => {
                for v in items {
                    if let Some(name) = pick(
                        v,
                        &[
                            "step",
                            "content",
                            "title",
                            "task",
                            "description",
                            "prompt",
                            "text",
                        ],
                    ) {
                        let state = pick(v, &["status", "state", "tool"]);
                        lines.push(state.map_or_else(|| name.into(), |s| format!("{name} ({s})")));
                    }
                }
            }
            _ => {}
        }
    }
    for part in tool["content"].as_array().into_iter().flatten() {
        if let Some(s) =
            pick(&part["content"], &["text"]).or_else(|| pick(part, &["content", "text"]))
        {
            lines.push(s.into());
        }
    }
    let files = diff::changes(tool, input);
    let structured = !lines.is_empty() || !files.is_empty() || cmd.is_some();
    let mut body = v_flex().min_w_0().gap_2().text_xs().line_height(px(20.));
    if !files.is_empty() {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        tool.to_string().hash(&mut hash);
        body = body.child(diff_view::render(
            files,
            format!("permission-diff:{}", hash.finish()),
            w,
            cx,
        ));
    }
    if let Some(command) = command {
        let colors = Colors::get(cx);
        body = body.child(
            div().id("permission-command").w_full().min_w_0().overflow_x_scroll()
                .rounded(px(6.)).bg(colors.muted).px_3().py_2()
                .font_family("Consolas").child(command),
        );
    }
    for s in lines {
        body = body.child(div().child(text(s)));
    }
    if !structured {
        body = body.child(
            div()
                .font_family("Consolas")
                .child(serde_json::to_string_pretty(tool).unwrap_or_default()),
        );
    }
    body
}
