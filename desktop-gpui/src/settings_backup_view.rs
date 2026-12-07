use super::*;
use gpui_kit::component::Icon;

impl Backup {
    fn progress_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let progress = &self.feed.read(cx).value;
        let phase = progress["phase"].as_str().unwrap_or_default();
        let (title,done,total)=match self.upload_progress {
            Some((sent,total))=>(label(&["BackupSettings","restore","uploading"]),sent as f64,Some(total as f64)),
            None=>(label(&["BackupSettings","progress",phase]),progress["processedBytes"].as_f64().unwrap_or_default(),progress["totalBytes"].as_f64().filter(|n|*n>0.))
        };
        let ratio = total.map(|n| (done / n).clamp(0., 1.) as f32);
        v_flex()
            .gap_1()
            .text_xs()
            .line_height(rems(1.))
            .text_color(c.muted_fg)
            .child(h_flex().justify_between().child(title).children(
                total.map(|total| {
                    format!("{:.1} / {:.1} MB", done / 1_048_576., total / 1_048_576.)
                }),
            ))
            .children(ratio.map(|ratio| {
                div()
                    .h(rems(0.375))
                    .rounded_full()
                    .bg(c.muted)
                    .child(div().h_full().w(relative(ratio)).bg(c.primary))
            }))
    }
    fn tabs(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut tabs = h_flex()
            .w_full()
            .h_9()
            .p(px(3.))
            .rounded(px(26.))
            .bg(c.muted);
        for (restore, title, icon) in [
            (false, "backup", IconName::Download),
            (true, "restore", IconName::Upload),
        ] {
            let active = self.restore_tab == restore;
            tabs = tabs.child(
                gpui_kit::base::Button::new(title)
                    .accessibility_label(label(&["BackupSettings", "tabs", title]))
                    .role(Role::Tab)
                    .selected(active)
                    .disabled(self.busy)
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_1p5()
                    .h_full()
                    .rounded(rems(0.875))
                    .text_sm()
                    .line_height(rems(1.25))
                    .text_color(c.foreground.opacity(if active { 1. } else { 0.6 }))
                    .when(active, |b| b.bg(c.background))
                    .child(Icon::from(icon).size(px(14.)))
                    .child(label(&["BackupSettings", "tabs", title]))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.restore_tab = restore;
                        cx.notify();
                    })),
            );
        }
        tabs
    }
    fn export_view(&self, cx: &Context<Self>) -> Div {
        let empty = self.pass.read(cx).value().is_empty();
        let mismatch = !empty && self.pass.read(cx).value() != self.confirm.read(cx).value();
        let fields = v_flex()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .line_height(rems(1.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["BackupSettings", "export", "passphrase"])),
            )
            .child(
                Input::new(&self.pass).bg(cx.theme().input.opacity(0.3))
                    .h_9()
                    .rounded(px(26.))
                    .aria_label("备份口令")
                    .disabled(self.busy),
            )
            .when(!empty, |v| {
                v.child(
                    Input::new(&self.confirm).bg(cx.theme().input.opacity(0.3))
                        .h_9()
                        .rounded(px(26.))
                        .aria_label("确认口令")
                        .disabled(self.busy),
                )
            })
            .when(mismatch, |v| {
                v.child(
                    form::status(
                        &label(&["BackupSettings", "export", "passphraseMismatch"]),
                        true,
                        cx,
                    )
                    .text_size(rems(0.6875)),
                )
            })
            .child(if empty {
                warning(
                    &label(&["BackupSettings", "export", "noPassphraseWarning"]),
                    false,
                    cx,
                )
            } else {
                form::status(
                    &label(&["BackupSettings", "export", "passphraseLossWarning"]),
                    false,
                    cx,
                )
                .text_size(rems(0.6875))
            });
        v_flex().gap_4().items_start().child(fields.w_full()).child(
            Button::new("export-backup")
                .primary()
                .h_8()
                .px_3()
                .text_sm()
                .line_height(rems(1.25))
                .rounded(px(26.))
                .label(label(&["BackupSettings", "export", "button"]))
                .disabled(self.busy || mismatch)
                .on_click(cx.listener(|s, _, w, cx| s.export(w, cx))),
        )
    }
}
pub(super) fn warning(message: &str, destructive: bool, cx: &App) -> Div {
    let color = if destructive {
        rgb(0xf87171)
    } else {
        rgb(0xf59e0b)
    };
    h_flex()
        .items_start()
        .gap_2()
        .px_3()
        .py_2()
        .border_1()
        .border_color(Hsla::from(color).opacity(0.3))
        .bg(Hsla::from(color).opacity(0.05))
        .rounded_md()
        .child(
            Icon::from(IconName::ShieldAlert)
                .size(px(14.))
                .text_color(color),
        )
        .child(
            form::status(message, false, cx)
                .text_size(rems(0.6875))
                .text_color(color),
        )
}
impl Render for Backup {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        v_flex()
            .p_4()
            .gap_4()
            .border_1()
            .border_color(c.border)
            .rounded(rems(0.875))
            .bg(c.panel)
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::from(IconName::DatabaseBackup).size_4())
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&["BackupSettings", "title"])),
                    ),
            )
            .child(
                form::status(&label(&["BackupSettings", "description"]), false, cx)
                    .text_xs()
                    .line_height(rems(1.)),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(self.tabs(cx))
                    .child(div().pt_2().child(if self.restore_tab {
                        self.restore_view(cx)
                    } else {
                        self.export_view(cx)
                    })),
            )
            .when(self.busy && (self.upload_progress.is_some() || !self.feed.read(cx).value.is_null()), |v| {
                v.child(self.progress_view(cx))
            })
            .when(
                (self.busy && self.upload_progress.is_none() && self.feed.read(cx).value.is_null()) || !self.message.is_empty(),
                |v| {
                    v.child(
                        form::status(
                            if self.busy && self.message.is_empty() {
                                "处理中…"
                            } else {
                                &self.message
                            },
                            false,
                            cx,
                        )
                        .text_xs()
                        .line_height(rems(1.)),
                    )
                },
            )
            .children(
                self.error
                    .as_ref()
                    .map(|e| form::status(e, true, cx).text_xs().line_height(rems(1.))),
            )
    }
}
