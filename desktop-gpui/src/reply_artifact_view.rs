use super::*;
use gpui_kit::{assets::IconName, base::Button};
impl Workspace {
    pub(crate) fn open_registered_file(
        &mut self,
        path: &std::path::Path,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(item) = self
            .reply_artifacts
            .items
            .iter()
            .find(|item| {
                self.active(item.conversation_id) && std::path::Path::new(&item.path) == path
            })
            .cloned()
        else {
            return false;
        };
        self.open_reply_artifact(item, w, cx);
        true
    }
    pub(crate) fn reply_artifact_cards(
        &self,
        registration: &Registration,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let items: Vec<_> = self
            .reply_artifacts
            .items
            .iter()
            .filter(|a| {
                registration.matches(
                    a,
                    self.project.as_ref().map(|p| std::path::Path::new(&p.path)),
                )
            })
            .collect();
        if items.is_empty() {
            return div();
        }
        let c = Colors::get(cx);
        let more = self.all_button(&items, cx);
        let header = artifact_header(items.len(), c, more);
        let (images, files): (Vec<_>, Vec<_>) = items.into_iter().partition(|a| {
            a.kind == "url" && a.status == "available" && super::operations::image_artifact(a)
        });
        let mut rows = v_flex().w_full().min_w_0().gap_2();
        if !images.is_empty() {
            rows = rows.child(self.artifact_carousel((&images, true), w, cx));
        }
        if !files.is_empty() {
            rows = rows.child(self.artifact_carousel((&files, false), w, cx));
        }
        v_flex()
            .w_full()
            .min_w_0()
            .mt_3()
            .pt_3()
            .border_t_1()
            .border_color(c.border.opacity(0.6))
            .child(header)
            .child(rows)
    }

    fn all_button(&self, items: &[&Artifact], cx: &Context<Self>) -> Option<Button> {
        const INLINE_LIMIT: usize = 4;
        if items.len() <= INLINE_LIMIT {
            return None;
        }
        let c = Colors::get(cx);
        // 只有打开弹窗时才复制对应文件的快照，避免每一帧复制文件路径。
        let ids: Vec<_> = items.iter().map(|item| item.id).collect();
        let count = items.len();
        Some(
            Button::new(("reply-artifact-all", items[0].id as usize))
                .accessibility_label("查看全部本轮成果")
                .flex_shrink_0()
                .text_size(px(11.))
                .line_height(px(16.))
                .rounded_md()
                .text_color(c.primary_text())
                .hover(move |v| v.underline())
                .focus_visible(move |v| v.bg(c.muted))
                .child(artifact_label("currentReplyViewAll"))
                .on_click(cx.listener(move |s, _, w, cx| {
                    let mut all = Vec::with_capacity(count);
                    let mut next = ids.iter().copied().peekable();
                    for item in &s.reply_artifacts.items {
                        if next.next_if_eq(&item.id).is_some() {
                            all.push(item.clone());
                        }
                    }
                    if all.len() == count {
                        s.open_reply_artifact_collection(all, w, cx);
                    }
                })),
        )
    }

    pub(super) fn reply_artifact_tile(
        &self,
        item: &Artifact,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Button {
        let c = Colors::get(cx);
        let id = item.id;
        let (kind, _, _) = item.visual();
        let status = item.status_label();
        Button::new(("reply-artifact", item.id as usize))
            .accessibility_label(format!("预览成果：{}", item.display_name))
            .tooltip({
                let name = item.display_name.clone();
                move |w, cx| gpui_kit::component::tooltip::Tooltip::new(name.clone()).build(w, cx)
            })
            .flex()
            .items_center()
            .justify_start()
            .w(px(super::carousel::FILE_WIDTH))
            .min_h(px(64.))
            .flex_shrink_0()
            .gap_2()
            .px_3()
            .py_2()
            .rounded(px(8.))
            .border_1()
            .border_color(c.border)
            .bg(c.panel.opacity(0.4))
            .hover(move |v| v.bg(c.muted))
            .focus_visible(move |v| {
                v.border_color(c.primary).shadow(vec![BoxShadow::new(
                    px(0.),
                    px(0.),
                    c.primary.opacity(0.5),
                )
                .spread_radius(px(2.))])
            })
            .child(item.tile_glyph(w, cx))
            .child(artifact_description(item, (kind, status), c))
            .on_click(cx.listener(move |s, _, w, cx| s.select_reply_artifact(id, w, cx)))
    }
}
impl Artifact {
    fn tile_glyph(&self, w: &mut Window, cx: &mut App) -> Div {
        let (kind, icon, color) = self.visual();
        let glyph = if kind == "图片" && self.kind == "file" && self.status == "available" {
            crate::artifact_thumbnail::tile((self.thumbnail_key(), &self.path, None), w, cx)
        } else {
            Icon::from(icon)
                .size(px(20.))
                .text_color(white())
                .into_any_element()
        };
        h_flex()
            .size(px(36.))
            .flex_shrink_0()
            .justify_center()
            .rounded(px(10.))
            .bg(rgb(color))
            .border_1()
            .border_color(white().opacity(0.2))
            .overflow_hidden()
            .child(glyph)
    }

    pub(super) fn thumbnail_key(&self) -> SharedString {
        format!("reply-thumbnail:{}:{}", self.id, self.last_checked_at).into()
    }

    pub(super) fn visual(&self) -> (&'static str, IconName, u32) {
        crate::artifact_kind::visual(&self.kind, &self.path, &self.display_name)
    }
    pub(super) fn status_label(&self) -> &'static str {
        match self.status.as_str() {
            "missing" => artifact_label("fileMissing"),
            "inaccessible" => artifact_label("fileInaccessible"),
            _ => artifact_label("currentReplyStatusAvailable"),
        }
    }
}

pub(super) fn artifact_label(key: &str) -> &'static str {
    crate::native_language::active_catalog()["Folder"]["taskArtifacts"][key]
        .as_str()
        .unwrap_or_default()
}

fn artifact_header(count: usize, c: Colors, more: Option<Button>) -> Div {
    h_flex()
        .gap_2()
        .mb(px(6.))
        .px_1()
        .child(
            Icon::from(IconName::PackageOpen)
                .size(px(16.))
                .text_color(c.muted_fg),
        )
        .child(
            div()
                .flex_1()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .min_w_0()
                .truncate()
                .child(text(artifact_label("currentReplyTitle"))),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(c.muted_fg)
                .flex_shrink_0()
                .child(text(
                    artifact_label("currentReplyCount").replace("{count}", &count.to_string()),
                )),
        )
        .children(more)
}

fn artifact_description(item: &Artifact, (kind, status): (&str, &str), c: Colors) -> Div {
    v_flex()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .truncate()
                .text_sm()
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .child(text(item.display_name.clone())),
        )
        .child(
            div()
                .truncate()
                .text_xs()
                .line_height(px(16.))
                .text_color(c.muted_fg)
                .child(text(kind.to_owned())),
        )
        .child(
            div()
                .mt(px(2.))
                .text_size(px(11.))
                .flex()
                .items_center()
                .gap_1()
                .min_w_0()
                .line_height(px(16.))
                .text_color(c.muted_fg)
                .when(item.status != "available", |row| {
                    row.child(
                        Icon::from(IconName::CircleAlert)
                            .size_3()
                            .text_color(c.danger()),
                    )
                })
                .child(div().min_w_0().truncate().child(text(status.to_owned()))),
        )
}
