use super::Reference;
use crate::appearance::Colors;
use gpui_kit::{
    assets::IconName,
    component::{h_flex, tooltip::Tooltip},
    *,
};

pub(super) fn element((reference, owner): (&Reference, &WeakEntity<crate::workspace::Workspace>), id: usize, w: &Window, cx: &App) -> AnyElement {
    let label = crate::plugin_presentation::label(reference.slug.as_deref().filter(|_| reference.kind == "plugin"), &reference.label, cx).to_owned();
    let colors = Colors::get(cx);
    let is_plugin = reference.kind == "plugin";
    let (category, icon) = match reference.kind {
        "plugin" => ("插件", IconName::Boxes),
        "skill" => ("技能", IconName::BookOpen),
        "folder" => ("文件夹", IconName::Folder),
        "agent" => ("智能体", IconName::UserRound),
        "session" => ("会话", IconName::MessageSquareText),
        "commit" => ("提交", IconName::GitBranch),
        "element" => ("页面元素", IconName::MousePointer2),
        "task" => ("任务", IconName::Workflow),
        _ => ("附件", crate::attachment_badge::file_icon(&label)),
    };
    let rem = w.rem_size();
    let icon_size = if is_plugin { rem } else { rem * 0.875 };
    let max_width = if is_plugin { rem * 8.5 } else { rem * 18. };
    let mut chip = h_flex()
        .id(("history-reference", id))
        .role(Role::Image)
        .aria_label(format!("{category}：{label}"))
        .min_w_0()
        .max_w(max_width)
        .items_center()
        .border_1()
        .border_color(colors.border.opacity(0.7))
        .bg(colors.muted.opacity(0.45))
        .font_weight(FontWeight::MEDIUM);
    chip = if is_plugin {
        chip.h(rem * 1.75)
            .px_2()
            .gap(rem * 0.375)
            .rounded(rem * 0.5)
            .text_xs()
            .text_color(colors.foreground.opacity(0.9))
    } else {
        chip.h(rem * 1.25)
            .px(rem * 0.375)
            .gap_1()
            .rounded(px(4.))
            .text_size(rem * (0.875 * 0.82))
            .text_color(colors.foreground.opacity(0.8))
    };
    if let Some(target) = reference.target.clone() {
        let owner = owner.clone();
        chip = chip.role(Role::Link).cursor_pointer().on_click(move |_, w, cx| {
            let _ = owner.update(cx, |s, cx| s.open_message_link(&target, w, cx));
        });
    }
    let glyph = if reference.kind == "agent" {
        reference.slug.as_deref().and_then(crate::agent_glyph::image)
            .map(|image| img(image).size(icon_size).into_any_element())
    } else { None };
    chip.child(glyph.unwrap_or_else(|| crate::plugin_presentation::icon(
        reference.slug.as_deref(),
        icon,
        icon_size,
        cx,
    )))
    .child(div().min_w_0().truncate().child(label.clone()))
    .tooltip(move |w, cx| Tooltip::new(label.clone()).build(w, cx))
    .into_any_element()
}
