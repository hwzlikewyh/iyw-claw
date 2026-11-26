use super::view::{icon, line};
use super::*;
use gpui_kit::component::button::{Button as Action, ButtonVariants};
use gpui_kit::component::Disableable;

impl Picker {
    pub(super) fn footer_actions(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .gap_2()
            .child(
                Action::new("reference-cancel")
                    .w(px(54.))
                    .outline()
                    .rounded_full()
                    .h(px(36.))
                    .label("取消")
                    .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
            )
            .child(
                Action::new("reference-confirm")
                    .w(px(82.))
                    .primary()
                    .rounded_full()
                    .h(px(36.))
                    .label("添加引用")
                    .disabled(self.selection.is_none())
                    .on_click(cx.listener(|s, _, w, cx| {
                        if let Some(choice) = s.selection.clone() {
                            s.insert(choice, w, cx);
                        }
                    })),
            )
    }
    pub(super) fn workspace(&self, cx: &Context<Self>) -> Div {
        let Some(project) = &self.project else {
            return div().child("当前没有活跃工作区");
        };
        let root = PathBuf::from(&project.path);
        let browse = line(
            "reference-workspace-tree",
            "选择工作区内的文件或文件夹",
            Colors::get(cx),
        )
        .h(px(36.))
        .gap_2()
        .px_3()
        .py_2()
        .child(icon(
            if self.tree_open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            },
            px(16.),
        ))
        .child("选择工作区内的文件或文件夹")
        .on_click(cx.listener(move |s, _, _, cx| {
            s.tree_open = !s.tree_open;
            if s.tree_open {
                s.load_directory(root.clone(), cx);
            }
            cx.notify();
        }));
        v_flex()
            .gap_2()
            .child(self.workspace_root(project, cx))
            .child(v_flex().child(browse).when(self.tree_open, |body| {
                body.child(self.tree_panel(Path::new(&project.path), cx))
            }))
    }
    pub(super) fn workspace_root(&self, project: &Project, cx: &Context<Self>) -> Button {
        let folder = PathBuf::from(&project.path);
        let c = Colors::get(cx);
        line("reference-entire", "引用整个工作区", c)
            .gap_3()
            .p_3()
            .h(px(60.))
            .bg(c.muted.opacity(0.4))
            .child(icon(IconName::Folder, px(16.)))
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .line_height(px(20.))
                            .child("引用整个工作区"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c.muted_fg)
                            .truncate()
                            .line_height(px(16.))
                            .child(project.path.clone()),
                    ),
            )
            .child(icon(IconName::ChevronRight, px(16.)))
            .on_click(
                cx.listener(move |s, _, w, cx| s.insert(Choice::directory(folder.clone()), w, cx)),
            )
    }
}
