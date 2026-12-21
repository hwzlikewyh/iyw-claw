use super::*;
use crate::dialog_controls as controls;
use gpui_kit::base::Button as BaseButton;

fn glyph(name: &str, scale: f32) -> Icon {
    let data: &[u8] = match name {
        "home" => include_bytes!("../assets/dialog/House.svg"),
        "up" => include_bytes!("../assets/dialog/ChevronUp.svg"),
        "open" => include_bytes!("../assets/dialog/FolderOpen.svg"),
        "arrow" => include_bytes!("../assets/dialog/ChevronRight.svg"),
        _ => include_bytes!("../assets/dialog/Folder.svg"),
    };
    Icon::default().data(data).size(px(16. * scale))
}

impl DirectoryBrowser {
    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let metrics = controls::Metrics::new(self.scale.get(), cx);
        let home = BaseButton::new("directory-home")
            .accessibility_label("回到主目录")
            .size(metrics.dp(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(metrics.dp(26.))
            .hover(|s| s.bg(rgb(0xf5f5f5)))
            .child(glyph("home", self.scale.get()))
            .on_click(cx.listener(|s, _, w, cx| s.load(String::new(), Intent::Root, w, cx)));
        let up = BaseButton::new("directory-up")
            .accessibility_label("返回上级目录")
            .size(metrics.dp(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(metrics.dp(26.))
            .hover(|s| s.bg(rgb(0xf5f5f5)))
            .child(glyph("up", self.scale.get()))
            .on_click(cx.listener(|s, _, w, cx| s.up(w, cx)));
        h_flex().gap(metrics.dp(4.)).child(home).child(up).child(
            div()
                .flex_1()
                .min_w_0()
                .font_family(cx.theme().mono_font_family.clone())
                .child(Styled::h(
                    metrics.field(&self.path, "输入目录路径...", false),
                    metrics.dp(32.),
                )),
        )
    }

    fn entry_row(&self, entry: &Entry, depth: usize, cx: &mut Context<Self>) -> Div {
        let metrics = controls::Metrics::new(self.scale.get(), cx);
        let expanded = self.expanded.contains(&entry.path);
        let dir = entry.path.clone();
        let arrow_dir = dir.clone();
        let arrow = glyph("arrow", self.scale.get())
            .size(metrics.dp(14.))
            .text_color(rgb(0x737373))
            .transform(Transformation::rotate(percentage(if expanded {
                0.25
            } else {
                0.
            })));
        let expand = BaseButton::new(SharedString::from(format!("expand:{dir}")))
            .accessibility_label(format!(
                "{} {}",
                if expanded { "收起" } else { "展开" },
                entry.name
            ))
            .size(metrics.dp(18.))
            .flex_shrink_0()
            .p(metrics.dp(2.))
            .disabled(!entry.has_children)
            .child(
                div()
                    .opacity(if entry.has_children { 1. } else { 0. })
                    .child(arrow),
            )
            .on_click(cx.listener(move |s, _, w, cx| s.toggle(arrow_dir.clone(), w, cx)));
        let row = BaseButton::new(SharedString::from(format!("directory:{dir}")))
            .accessibility_label(entry.name.clone())
            .flex()
            .items_center()
            .gap(metrics.dp(4.))
            .flex_1()
            .min_w_0()
            .justify_start()
            .h(metrics.dp(20.))
            .child(
                glyph(if expanded { "open" } else { "folder" }, self.scale.get())
                    .text_color(rgb(0x2b7fff)),
            )
            .child(div().truncate().child(controls::text(entry.name.clone())))
            .on_click(cx.listener(move |s, event: &ClickEvent, w, cx| {
                s.set_path(dir.clone(), w, cx);
                if event.click_count() == 2 {
                    s.load(dir.clone(), Intent::Select, w, cx);
                }
            }));
        let selected = self.path.read(cx).value();
        h_flex()
            .w_full()
            .h(metrics.dp(28.))
            .gap(metrics.dp(4.))
            .rounded(metrics.dp(4.))
            .pl(metrics.dp(depth as f32 * 20. + 8.))
            .pr(metrics.dp(8.))
            .py(metrics.dp(4.))
            .when(
                Path::new(selected.as_ref()) == Path::new(&entry.path),
                |s| s.bg(cx.theme().accent),
            )
            .hover(|s| s.bg(rgb(0xf5f5f5).opacity(0.5)))
            .child(expand)
            .child(row)
    }

    fn tree_rows(&self, parent: &str, depth: usize, cx: &mut Context<Self>) -> Div {
        let metrics = controls::Metrics::new(self.scale.get(), cx);
        let mut list = v_flex().min_w_0();
        if self.loading.contains(parent) {
            return list.child(
                div()
                    .py_2()
                    .pl(metrics.dp(depth as f32 * 20. + 8.))
                    .child(controls::text("加载中...")),
            );
        }
        let Some(entries) = self.tree.get(parent) else {
            return list;
        };
        if entries.is_empty() {
            return list.child(
                div()
                    .py_2()
                    .pl(metrics.dp(depth as f32 * 20. + 28.))
                    .text_color(rgb(0x737373))
                    .child(controls::text("此目录为空")),
            );
        }
        for entry in entries {
            list = list.child(self.entry_row(entry, depth, cx));
            if self.expanded.contains(&entry.path) {
                list = list.child(self.tree_rows(&entry.path, depth + 1, cx));
            }
        }
        list
    }

    fn footer(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let metrics = controls::Metrics::new(self.scale.get(), cx);
        let enabled = !self.path.read(cx).value().trim().is_empty() && !self.confirming;
        let cancel = metrics
            .button("directory-cancel", "取消", false)
            .on_click(cx.listener(|s, _, w, cx| {
                s.close(w, cx);
            }));
        let select = metrics
            .button("directory-select", "选择", true)
            .disabled(!enabled)
            .on_click(cx.listener(|s, _, w, cx| {
                let path = s.path.read(cx).value().trim().to_owned();
                if !path.is_empty() {
                    s.load(path, Intent::Select, w, cx);
                }
            }));
        metrics.footer(window).child(cancel).child(select)
    }
}

impl Render for DirectoryBrowser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let metrics = controls::Metrics::new(self.scale.get(), cx);
        let content = v_flex()
            .p(metrics.dp(4.))
            .child(self.tree_rows(&self.root, 0, cx))
            .when(self.error && self.loading.is_empty(), |s| {
                s.child(
                    div()
                        .p_4()
                        .text_center()
                        .text_color(rgb(0xe7000b))
                        .child(controls::text("加载目录失败")),
                )
            });
        let tree = div()
            .id("directory-tree")
            .h(metrics.dp(300.))
            .overflow_y_scroll()
            .border_1()
            .border_color(rgb(0xe5e5e5))
            .rounded(metrics.dp(8.))
            .child(content);
        metrics
            .surface("浏览目录", None, cx)
            .child(
                v_flex()
                    .gap(metrics.dp(12.))
                    .child(self.toolbar(cx))
                    .child(tree),
            )
            .child(self.footer(window, cx))
    }
}
