use super::*;
use crate::motion::DialogLayout;
use gpui_kit::{
    base::Button,
    component::{h_flex, scroll::ScrollableElement, v_flex, Icon},
};

struct Collection {
    owner: WeakEntity<Workspace>,
    items: Vec<Artifact>,
}

pub(super) fn open(workspace: &mut Workspace, items: Vec<Artifact>, w: &mut Window, cx: &mut Context<Workspace>) {
    let owner = cx.weak_entity();
    let content = cx.new(|_| Collection { owner, items });
    workspace.open_native_dialog(
            (
                DialogLayout::Artifact,
                "本轮成果",
                std::rc::Rc::new(move |_, _| content.clone().into_any_element()),
                std::rc::Rc::new(|_| true),
            ),
            w,
            cx,
    );
}

impl Render for Collection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::appearance::Colors::get(cx);
        let mut content = v_flex().w_full().overflow_y_scrollbar().max_h(px(560.));
        content = content.child(
            h_flex()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(colors.border)
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child("本轮成果"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.muted_fg)
                        .child(format!("{} 项", self.items.len())),
                ),
        );
        let mut rows = v_flex().gap_1().p_3().w_full();
        for (index, item) in self.items.iter().enumerate() {
            let selected = item.clone();
            let owner = self.owner.clone();
            let (kind, icon) = super::view::artifact_type(item);
            let status = match item.status.as_str() {
                "available" => "可用".to_owned(),
                "missing" => "文件已不存在".to_owned(),
                "inaccessible" => "无法访问".to_owned(),
                _ => item.status.clone(),
            };
            rows = rows.child(
                Button::new(("reply-artifact-collection", index))
                    .accessibility_label(format!("预览成果：{}", item.display_name))
                     .tooltip({
                        let name = item.display_name.clone();
                        move |w, cx| gpui_kit::component::tooltip::Tooltip::new(name.clone()).build(w, cx)
                    })
                    .flex()
                    .items_center()
                    .justify_start()
                    .w_full()
                    .min_h(px(64.))
                    .gap_2()
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.panel.opacity(0.4))
                    .hover(move |button| button.bg(colors.muted))
                    .child(
                        h_flex()
                            .size(px(36.))
                            .flex_shrink_0()
                            .justify_center()
                            .rounded(px(10.))
                            .bg(super::view::artifact_color(kind))
                            .border_1()
                            .border_color(white().opacity(0.2))
                            .child(Icon::from(icon).size(px(20.)).text_color(white())),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .items_start()
                            .child(div().truncate().text_sm().child(item.display_name.clone()))
                            .child(div().text_xs().text_color(colors.muted_fg).child(kind))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if item.status == "available" {
                                        colors.muted_fg
                                    } else {
                                        colors.danger()
                                    })
                                    .child(status),
                            ),
                    )
                    .on_click(move |_, w, cx| {
                        let selected = selected.clone();
                        let _ = owner.update(cx, |workspace, cx| {
                            workspace.open_reply_artifact(selected, w, cx);
                        });
                    }),
            );
        }
        content.child(rows)
    }
}
