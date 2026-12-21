use super::*;
use gpui_kit::component::spinner::Spinner;
use std::borrow::Cow;

fn object(v: &Value) -> Cow<'_, Value> {
    match v.as_str().and_then(|s| serde_json::from_str(s).ok()) {
        Some(v) => Cow::Owned(v),
        None => Cow::Borrowed(v),
    }
}
fn pick<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| v[*k].as_str().map(str::trim).filter(|s| !s.is_empty()))
}
fn option_label(o: &Value) -> String {
    let name = o["name"].as_str().unwrap_or("");
    let id = o["option_id"].as_str().unwrap_or("");
    const PREFIX: &str = "Allow Commands Starting With ";
    if name
        .get(..PREFIX.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(PREFIX))
    {
        return format!("允许以 {} 开头的命令", name[PREFIX.len()..].trim());
    }
    match o["kind"].as_str() {
        Some("allow_once") => "仅允许一次",
        Some("allow_always") if format!("{name} {id}").to_lowercase().contains("session") => {
            "本会话允许"
        }
        Some("allow_always") => "始终允许",
        Some("reject_once") => "拒绝",
        Some("reject_always") => "始终拒绝",
        _ => name,
    }
    .into()
}
impl Workspace {
    pub(super) fn permission_card(
        &self,
        (v,cards): (&Value,&Cards),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = Colors::get(cx);
        let tool = object(&v["tool_call"]);
        let raw = [
            "rawInput",
            "raw_input",
            "input",
            "arguments",
            "params",
            "payload",
        ]
        .iter()
        .find_map(|k| tool.get(*k))
        .unwrap_or(&Value::Null);
        let input = object(raw);
        let kind =
            pick(&tool, &["kind", "tool_name", "toolName", "name", "type"]).unwrap_or("工具");
        let cmd = ["command", "cmd", "script", "argv", "args", "command_args"]
            .into_iter()
            .find_map(|k| input.get(k).or_else(|| tool.get(k)));
        let title = if cmd.is_some() {
            pick(&input, &["justification", "description", "reason"])
                .or_else(|| pick(&tool, &["justification", "description", "reason"]))
                .unwrap_or("执行当前任务所需的操作")
        } else {
            pick(&tool, &["title", "tool_name", "toolName", "name"]).unwrap_or(kind)
        };
        let mut body = v_flex().min_w_0().px_4().pb_3().gap_2().child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(text(title.to_owned())),
        );
        body = body.child(detail::details(&tool, &input, cmd, (w, cx)));
        if let Some(cwd) = pick(
            &input,
            &["cwd", "workdir", "working_directory", "workingDirectory"],
        )
        .or_else(|| {
            pick(
                &tool,
                &["cwd", "workdir", "working_directory", "workingDirectory"],
            )
        }) {
            body = body.child(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(glyph("folder", 14.))
                    .child(div().min_w_0().child(text(format!("工作目录：{cwd}")))),
            );
        }
        v_flex()
            .id("permission")
            .role(Role::Group)
            .aria_label("需要你的授权")
            .w_full()
            .mb_3()
            .rounded(px(10.))
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .max_h(px(
                (f32::from(w.viewport_size().height) * 0.5 - 12.).max(180.)
            ))
            .min_h_0()
            .overflow_hidden()
            .shadow_sm()
            .child(header(kind, v["queued"].as_u64().unwrap_or_default(), c))
            .child(
                div()
                    .id("permission-body")
                    .min_h_0()
                    .flex_1()
                    .overflow_y_scroll()
                    .child(body),
            )
            .child(self.permission_buttons((v,cards), w, cx))
    }
    fn permission_buttons(&self, (v,cards):(&Value,&Cards), w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut left = h_flex().min_w_0().max_w_full().flex_wrap().gap_2();
        let mut right = h_flex().min_w_0().max_w_full().flex_wrap().justify_end().gap_2();
        let mut opts: Vec<_> = v["options"].as_array().into_iter().flatten().collect();
        let primary = opts
            .iter()
            .find(|o| o["kind"] == "allow_once")
            .and_then(|o| o["option_id"].as_str());
        opts.sort_by_key(|o| o["option_id"].as_str() == primary);
        for (i, opt) in opts.into_iter().enumerate() {
            let Some(id) = opt["option_id"].as_str() else {
                continue;
            };
            let Some(req) = v["request_id"].as_str() else {
                continue;
            };
            let reject = opt["kind"].as_str().unwrap_or("").starts_with("reject");
            let accent = Some(id) == primary;
            let pending = cards.permission.sending.as_deref() == Some(id);
            let mut b = Button::new(("permission-option", i))
                .accessibility_label(option_label(opt))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .px(px(12.))
                .py(px(8.))
                .min_h(px(36.))
                .rounded(px(8.))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .disabled(cards.permission.sending.is_some())
                .styles(|s| s.disabled(|b| b.opacity(0.5)));
            if accent {
                b = b.bg(c.primary).text_color(white());
            } else if !reject {
                b = b.border_1().border_color(c.border).bg(c.field());
            }
            b = if pending && w.is_visible() && !cx.reduce_motion() {
                b.child(Spinner::new())
            } else {
                b.child(glyph(
                    if reject {
                        "x"
                    } else if accent {
                        "check"
                    } else {
                        "allow"
                    },
                    14.,
                ))
            };
            let target=cards.target.clone();
            let (req, id) = (req.to_owned(), id.to_owned());
            b = b
                .child(text(option_label(opt)))
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.send_reply((target.clone(),&req), Reply::Permission(id.clone()), cx)
                }));
            if reject {
                left = left.child(b);
            } else {
                right = right.child(b);
            }
        }
        v_flex()
            .flex_shrink_0()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(c.border.opacity(0.6))
            .gap_3()
            .when(cards.permission.failed, |v| {
                v.child(
                    div()
                        .text_xs()
                        .text_color(c.danger())
                        .child(text("授权结果未能发送，请重试。")),
                )
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(left)
                    .child(right.ml_auto()),
            )
    }
}
fn header(kind: &str, queued: u64, c: Colors) -> Div {
    let icon = h_flex()
        .size(px(36.))
        .justify_center()
        .rounded(px(10.))
        .bg(rgb(0xf59e0b).opacity(0.1))
        .text_color(rgb(0xd97706))
        .child(glyph("shield", 18.));
    let info = v_flex()
        .flex_1()
        .gap_1()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(text("需要你的授权")),
        )
        .child(
            div()
                .text_xs()
                .text_color(c.muted_fg)
                .child(text("确认以下操作后，将继续执行。")),
        );
    h_flex()
        .flex_shrink_0()
        .px_4()
        .py_3()
        .items_center()
        .gap_3()
        .child(icon)
        .child(info)
        .child(
            div()
                .rounded(px(8.))
                .border_1()
                .border_color(c.border)
                .px_2()
                .text_size(px(10.))
                .child(text(kind.to_owned())),
        )
        .when(queued > 0, |r| {
            r.child(
                div()
                    .text_size(px(10.))
                    .text_color(c.muted_fg)
                    .child(text(format!("还有 {queued} 项待审批"))),
            )
        })
}
#[path = "permission_details.rs"]
mod detail;

#[path = "permission_diff.rs"]
mod diff;
#[path = "permission_diff_view.rs"]
mod diff_view;
