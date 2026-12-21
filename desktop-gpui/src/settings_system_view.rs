use crate::choice_menu::ChoiceMenu;
use super::*;
use gpui_kit::component::{checkbox::Checkbox, Icon};

pub(super) fn label(path: &[&str]) -> String {
    if let Some(value)=crate::native_language::label("",path){return value.to_owned();}
    static TEXT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let mut value = TEXT.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/settings-system-text.json"))
            .expect("system settings messages")
    });
    for part in path {
        value = &value[*part];
    }
    value.as_str().unwrap_or_default().into()
}
fn section((title, hint, icon): (String, String, IconName), body: Div, cx: &App) -> Div {
    let c = Colors::get(cx);
    v_flex()
        .p_4()
        .gap_4()
        .rounded(rems(0.875))
        .border_1()
        .border_color(c.border)
        .bg(c.panel)
        .child(
            h_flex()
                .gap_2()
                .child(Icon::from(icon).size_4().text_color(c.muted_fg))
                .child(
                    div()
                        .text_sm()
                        .line_height(rems(1.25))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                ),
        )
        .child(
            form::status(&hint, false, cx)
                .text_xs()
                .line_height(rems(1.25)),
        )
        .child(body)
}
impl System {
    fn proxy_view(&self, cx: &Context<Self>) -> Div {
        let disabled = self.loading || self.saving;
        let body = v_flex()
            .gap_4()
            .child(
                Checkbox::new("system-proxy")
                    .label(label(&["SystemSettings", "enableProxy"]))
                    .checked(self.settings["enabled"] == true)
                    .disabled(disabled || self.settings.is_null())
                    .on_click(cx.listener(|s, value, _, cx| s.save_proxy(*value, cx))),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        form::status(&label(&["SystemSettings", "proxyAddress"]), false, cx)
                            .text_xs()
                            .line_height(rems(1.))
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .child(
                        Input::new(&self.proxy).bg(cx.theme().input.opacity(0.3))
                            .h_9()
                            .rounded(px(26.))
                            .aria_label(label(&["SystemSettings", "proxyAddress"]))
                            .disabled(disabled),
                    )
                    .child(
                        form::status(
                            &label(&["SystemSettings", "proxyHint"])
                                .replace("{example}", "http://127.0.0.1:7890"),
                            false,
                            cx,
                        )
                        .text_size(rems(0.6875)),
                    ),
            )
            .children(
                self.error
                    .as_ref()
                    .map(|e| form::status(e, true, cx).text_xs().line_height(rems(1.))),
            );
        section(
            (
                label(&["SystemSettings", "proxyTitle"]),
                label(&["SystemSettings", "proxyDescription"]),
                IconName::Wifi,
            ),
            body,
            cx,
        )
    }
    fn language_view(&self, cx: &Context<Self>) -> Div {
        let selected = if self.language["mode"] == "system" {
            "followSystem"
        } else if self.language["language"] == "en" {
            "english"
        } else {
            "simplifiedChinese"
        };
        let owner = cx.weak_entity();
        let choice=Button::new("system-language").outline().h_9().w(rems(14.)).px_3().rounded(px(26.)).text_sm().line_height(rems(1.25)).label(label(&["Language",selected])).dropdown_caret(true)
            .disabled(self.loading || self.saving || self.language.is_null()).choices(label(&["SystemSettings", "appLanguage"]), move |menu| {
                for (key,caption) in [("system","followSystem"),("en","english"),("zh_cn","simplifiedChinese")] {
                    let owner=owner.clone();
                    menu.option(label(&["Language",caption]), caption == selected, move |_,cx|{
                        let _=owner.update(cx,|s,cx|{
                            let language=if key=="system" {s.language["language"].clone()} else {json!(key)};
                            s.save(("update_system_language_settings",json!({"mode":if key=="system"{"system"}else{"manual"},"language":language})),cx);
                        });
                    });
                }
            });
        let body = v_flex()
            .gap_2()
            .items_start()
            .child(
                form::status(&label(&["SystemSettings", "appLanguage"]), false, cx)
                    .text_xs()
                    .line_height(rems(1.))
                    .font_weight(FontWeight::MEDIUM),
            )
            .child(choice);
        section(
            (
                label(&["SystemSettings", "languageTitle"]),
                label(&["SystemSettings", "languageDescription"]),
                IconName::Languages,
            ),
            body,
            cx,
        )
    }
}
impl Render for System {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = v_flex()
            .gap_5()
            .child(self.proxy_view(cx))
            .child(self.language_view(cx))
            .child(self.report.clone())
            .child(self.backup.clone());
        form::page(
            "native-settings-system",
            (
                &label(&["SystemSettings", "sectionTitle"]),
                &label(&["SystemSettings", "sectionDescription"]),
                IconName::Settings,
            ),
            body,
            cx,
        )
    }
}
