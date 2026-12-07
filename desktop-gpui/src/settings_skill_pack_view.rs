use super::*;
use gpui_kit::component::ActiveTheme;
pub(super) fn label(path: &[&str]) -> String {
    if let Some(value)=crate::native_language::label("",path){return value.to_owned();}
    static TEXT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let mut value = TEXT.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/settings-skills-text.json"))
            .expect("skill settings messages")
    });
    for key in path {
        value = &value[*key];
    }
    value.as_str().unwrap_or_default().into()
}
impl SkillPack {
    fn auto_preview(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let prefs = preferences::Preferences::current(cx);
        h_flex()
            .mt_4()
            .gap_3()
            .justify_between()
            .px_4()
            .py_3()
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .child(
                v_flex()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::MEDIUM)
                            .child(label(&["OfficeToolsSettings", "autoPreviewLabel"])),
                    )
                    .child(
                        form::status(
                            &label(&["OfficeToolsSettings", "autoPreviewHint"]),
                            false,
                            cx,
                        )
                        .text_xs()
                        .line_height(rems(1.)),
                    ),
            )
            .child(
                Switch::new("office-auto-preview")
                    .checked(prefs.office_auto_preview)
                    .accessibility_label(label(&["OfficeToolsSettings", "autoPreviewLabel"]))
                    .on_click(cx.listener(|s, value, _, cx| {
                        let mut prefs = preferences::Preferences::current(cx);
                        prefs.office_auto_preview = *value;
                        if let Err(error) = prefs.save(cx) {
                            s.error("save-preview", error);
                        }
                        cx.notify();
                    })),
            )
    }
    fn install_log(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        div()
            .id("office-install-log")
            .max_h(px(200.))
            .overflow_y_scroll()
            .mt_3()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.5))
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(rems(0.6875))
            .line_height(rems(1.1))
            .child(
                v_flex().children(self.feed.read(cx).logs.iter().map(|line| {
                    div()
                        .text_color(if line.starts_with("ERROR:") {
                            c.danger()
                        } else {
                            c.muted_fg
                        })
                        .child(line.clone())
                })),
            )
    }
}
impl Render for SkillPack {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let office = self.family == Family::Office;
        let namespace = if office {
            "OfficeToolsSettings"
        } else {
            "InternetToolsSettings"
        };
        let header = h_flex()
            .items_start()
            .justify_between()
            .gap_3()
            .pb_4()
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .text_base()
                            .line_height(rems(1.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&[namespace, "title"])),
                    )
                    .child(
                        form::status(&label(&[namespace, "description"]), false, cx)
                            .mt_1()
                            .text_xs()
                            .line_height(rems(1.)),
                    ),
            )
            .child(
                Button::new("reload-skill-pack")
                    .outline()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(26.))
                    .icon(IconName::RefreshCw)
                    .label(if office {
                        label(&[namespace, "actions", "refresh"])
                    } else {
                        label(&[namespace, "refresh"])
                    })
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
            );
        v_flex()
            .size_full()
            .min_w_0()
            .p_4()
            .child(header)
            .child(self.tools_view(w, cx))
            .when(!self.feed.read(cx).logs.is_empty(), |v| {
                v.child(self.install_log(cx))
            })
            .when(office, |v| v.child(self.auto_preview(cx)))
            .when(!office, |v| v.child(self.channel_view(cx)))
            .when(!self.message.is_empty(), |v| {
                v.child(
                    form::status(&self.message, self.failed, cx)
                        .text_xs()
                        .line_height(rems(1.))
                        .mt_3(),
                )
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .mt_4()
                    .when(!office, |v| {
                        v.child(
                            div()
                                .mb_2()
                                .text_sm()
                                .line_height(rems(1.25))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label(&["InternetToolsSettings", "skillsTitle"])),
                        )
                    })
                    .child(div().flex_1().min_h_0().child(self.catalog_view(cx))),
            )
    }
}
