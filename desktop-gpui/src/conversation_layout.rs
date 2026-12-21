use crate::{appearance::Colors, service::Project, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        tooltip::Tooltip,
        Disableable, Icon, Sizable,
    },
    *,
};

#[path = "conversation_folder_picker.rs"]
mod folder_picker;
#[path = "conversation_branch_picker.rs"]
mod branch_picker;

impl Workspace {
    pub(crate) fn conversation_heading(&self, cx:&mut Context<Self>) -> Div {
        let title = self.selected.as_ref().and_then(|s| s.title.clone()).unwrap_or_default();
        let mut short: String = title.chars().take(12).collect();
        if title.chars().count() > 12 {
            short.push('…');
        }
        h_flex()
            .w_full()
            .min_w_0()
            .min_h(px(40.))
            .flex_shrink_0()
            .px_4()
            .py_1()
            .gap_3()
            .children((!title.is_empty()).then(||
                div()
                    .id("conversation-title")
                    .role(Role::Heading)
                    .aria_label(title.clone())
                    .min_w_0()
                    .max_w(rems(9.75))
                    .truncate()
                    .text_size(rems(0.8125))
                    .line_height(relative(1.5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(short)
                    .tooltip(move |w, cx| Tooltip::new(title.clone()).build(w, cx)),
            ))
            .child(div().flex_1())
            .child(h_flex().flex_shrink_0().gap_1()
                .children(self.tool_tasks_trigger(cx))
                .child(self.bot_trigger(cx))
                .children(self.side_eligible().then(|| self.side_trigger(cx)))
                .children(self.selected.as_ref().filter(|s|s.id>0).map(|_|self.share_trigger(cx))))
    }

    pub(crate) fn conversation_context(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = Colors::get(cx);
        let project = self.composer_folder();
        let displayed = project.and_then(|p| p.parent_id)
            .and_then(|id| self.projects.iter().find(|p| p.id == id)).or(project);
        let label = displayed
            .map_or("无文件夹模式", |p| p.name.as_str())
            .to_owned();
        let picker = Button::new("conversation-folder")
            .ghost()
            .xsmall()
            .h(rems(1.5))
            .px(rems(0.375))
            .gap(rems(0.125))
            .rounded_full()
            .text_xs()
            .text_color(c.muted_fg)
            .disabled(self.pending || self.busy)
            .accessibility_label(format!("工作目录：{label}"))
            .tooltip(format!("工作目录：{label}"))
            .child(Icon::from(IconName::Folder).size(rems(0.75)))
            .child(div().max_w(px(140.)).truncate().child(label))
            .child(Icon::from(IconName::ChevronDown).size(rems(0.75)));
        let picker = folder_picker::picker(picker, w, cx);
        let branch = project.zip(self.api.clone()).and_then(|(p, api)|
            branch_picker::picker((p, api, self.epoch, self.pending || self.busy), w, cx));
        h_flex().w_full().pl_2().pr_2().pt_1().gap_1().child(picker).children(branch)
    }

    fn composer_folder(&self) -> Option<&Project> {
        self.project.as_ref().filter(|p| !self.home.independent && p.kind != "chat")
    }

    fn change_composer_folder(
        &mut self,
        project: Option<Project>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.busy || !self.register_tab(None, cx) {
            return;
        }
        // 沿已有草稿标签切换，正在运行的会话保留自己的目录和草稿。
        let agent = self.selector_scope().0;
        self.restore_draft_in(Some((project, agent)), w, cx);
        self.rebuild_tree();
        self.draft.update(cx, |input, cx| input.focus(w, cx));
        cx.notify();
    }
}
