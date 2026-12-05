use super::*;
use crate::dialog_controls::Metrics;
use gpui_kit::component::{
    button::Button as SelectButton,
    menu::{DropdownMenu, PopupMenuItem},
    Disableable,
};

impl Render for FileDialog {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let points = self.action == "切片管理";
        let pad = if points && w.viewport_size().width >= px(640.) {
            24.
        } else if points {
            16.
        } else {
            20.
        };
        let mut body = v_flex()
            .relative()
            .w_full()
            .min_w_0()
            .min_h_0()
            .p(px(pad))
            .gap(px(if points { 12. } else { 24. }))
            .font(crate::dialog_controls::font())
            .text_size(px(14.))
            .line_height(px(20.))
            .text_color(Colors::get(cx).foreground)
            .child(self.heading(cx))
            .child(self.close_button(cx));
        if points {
            return body
                .h((w.viewport_size().height - px(32.)).min(px(736.)))
                .child(self.points_body(w, cx));
        }
        body = body.children(match self.action {
            "详细信息" => Some(self.details(cx).into_any_element()),
            "重命名" => Some(self.name_input(cx).into_any_element()),
            "移动到" => Some(self.destination_picker(cx)),
            _ => None,
        });
        if !self.error.is_empty() {
            body = body.child(self.error_view(cx));
        }
        v_flex().min_h_0().child(
            div()
                .id("library-form-scroll")
                .max_h(w.viewport_size().height - px(32.))
                .overflow_y_scroll()
                .child(body.child(self.footer(w, cx))),
        )
    }
}
impl FileDialog {
    fn heading(&self, cx: &App) -> Div {
        let description = match self.action {
            "重命名" => String::new(),
            "删除" => format!(
                "确定删除“{}”？此操作不可撤销。",
                field(&self.file, "fileName")
            ),
            _ => field(&self.file, "fileName").to_owned(),
        };
        v_flex()
            .min_w_0()
            .gap(px(6.))
            .pr(px(40.))
            .child(
                div()
                    .text_size(px(18.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(self.action)),
            )
            .when(!description.is_empty(), |v| {
                v.child(
                    div()
                        .min_w_0()
                        .text_color(Colors::get(cx).muted_fg)
                        .when(self.action != "删除", |v| v.truncate())
                        .child(text(description)),
                )
            })
    }
    fn close_button(&self, cx: &Context<Self>) -> Button {
        Button::new("library-dialog-close")
            .accessibility_label("关闭弹窗")
            .absolute()
            .right(px(16.))
            .top(px(16.))
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .disabled(self.busy)
            .child(crate::sidebar_controls::icon(
                include_bytes!("../assets/dialog/X.svg"),
                16.,
            ))
            .hover({
                let muted = Colors::get(cx).muted;
                move |s| s.bg(muted)
            })
            .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx)))
    }
    fn details(&self, cx: &App) -> Div {
        let file = &self.file;
        let rows = [
            ("名称", field(file, "fileName").to_owned()),
            ("大小", format_bytes(file["fileSize"].as_u64().unwrap_or(0))),
            ("格式", fallback(field(file, "fileExt")).to_uppercase()),
            ("解析状态", {
                let message = field(file, "docProcessMessage");
                if message.is_empty() {
                    "状态未知".into()
                } else {
                    message.into()
                }
            }),
            ("同步状态", fallback(field(file, "syncMessage")).into()),
            ("文件目录", field(file, "folderId").into()),
        ];
        let c = Colors::get(cx);
        let mut content = v_flex().gap_3();
        for (label, value) in rows {
            content = content.child(
                h_flex()
                    .items_start()
                    .justify_between()
                    .gap_4()
                    .pb_2()
                    .border_b_1()
                    .border_color(c.border.opacity(0.5))
                    .child(div().text_color(c.muted_fg).child(text(label)))
                    .child(div().max_w(relative(0.7)).text_right().child(text(value))),
            );
        }
        content
    }
    fn name_input(&self, cx: &App) -> Input {
        Styled::h(Input::new(&self.name), px(36.))
            .bg(Colors::get(cx).muted.opacity(0.4))
            .aria_label("文件名")
            .rounded_full()
            .disabled(self.busy)
    }
    fn destination_picker(&self, cx: &Context<Self>) -> AnyElement {
        let label = self
            .folders
            .iter()
            .find(|(id, _)| id == &self.destination)
            .map(|(_, n)| n.trim().to_owned())
            .unwrap_or_default();
        let folders = self.folders.clone();
        let owner = cx.weak_entity();
        let selected = self.destination.clone();
        SelectButton::new("library-destination")
            .outline()
            .label(label)
            .accessibility_label("目标文件夹")
            .dropdown_caret(true)
            .w_full()
            .h(px(36.))
            .rounded(px(6.))
            .justify_between()
            .disabled(self.busy)
            .dropdown_menu(move |mut menu, _, _| {
                menu = menu.scrollable(true).max_h(px(360.));
                for (id, name) in &folders {
                    let id = id.clone();
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(id == selected)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    s.destination = id.clone();
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }
    pub(super) fn footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let details = self.action == "详细信息";
        let cancel = if details { "关闭" } else { "取消" };
        let save = if details {
            "切片管理"
        } else if self.action == "删除" {
            "删除"
        } else {
            "保存"
        };
        Metrics(1.)
            .footer(w)
            .child(
                action_button("library-cancel", cancel, 0, cx)
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| s.dismiss(w, cx))),
            )
            .child(
                action_button(
                    "library-submit",
                    save,
                    if save == "删除" { 2 } else { 1 },
                    cx,
                )
                .disabled(!self.can_submit(cx))
                .on_click(cx.listener(move |s, _, w, cx| {
                    if details {
                        s.show_points(cx);
                    } else {
                        s.submit(w, cx);
                    }
                })),
            )
    }
    pub(super) fn error_view(&self, cx: &App) -> impl IntoElement {
        div()
            .id("library-dialog-error")
            .role(Role::Alert)
            .text_color(Colors::get(cx).danger())
            .child(text(self.error.clone()))
    }
}
pub(in crate::library_page) fn action_button(
    id: &'static str,
    label: &str,
    kind: u8,
    cx: &App,
) -> Button {
    let c = Colors::get(cx);
    let (bg, fg) = match kind {
        1 => (c.primary, white().into()),
        2 => (c.danger().opacity(0.08), c.danger()),
        _ => (c.muted, c.foreground),
    };
    Metrics(1.)
        .button(id, label.to_owned(), kind == 1)
        .bg(bg)
        .text_color(fg)
        .border_color(if kind == 0 {
            c.border
        } else {
            transparent_black()
        })
        .hover(move |s| s.bg(bg.opacity(0.85)))
}
fn fallback(s: &str) -> &str {
    if s.is_empty() {
        "—"
    } else {
        s
    }
}
fn format_bytes(n: u64) -> String {
    let digits = n.to_string();
    let mut s = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            s.push(',');
        }
        s.push(c);
    }
    s
}
