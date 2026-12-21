use crate::{native_language, scenario_content, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    component::{
        h_flex,
        input::InputContent,
        menu::{PopupMenu, PopupMenuItem},
        v_flex, ActiveTheme, Icon,
    },
    *,
};
use serde_json::{json, Value};

const ACTIONS: [(&str, IconName); 8] = [
    ("create-skill", IconName::Sparkles),
    ("create-plugin", IconName::Package),
    ("create-connector", IconName::Network),
    ("review", IconName::ChartNoAxesCombined),
    ("training", IconName::BriefcaseBusiness),
    ("proposal", IconName::ChartColumn),
    ("minutes", IconName::FileText),
    ("tracker", IconName::ClipboardList),
];
fn labels() -> &'static Value {
    &native_language::active_catalog()["Folder"]["chat"]["messageInput"]["quickCreate"]
}
pub(crate) fn title() -> &'static str {
    labels()["title"].as_str().unwrap_or("快捷创建")
}
pub(crate) fn actions() -> impl Iterator<Item = (&'static str, IconName, &'static str, &'static str)> {
    ACTIONS.into_iter().filter_map(|(key, icon)| {
        let row = &labels()[key];
        Some((key, icon, row["title"].as_str()?, row["summary"].as_str()?))
    })
}
fn append(original: InputContent, key: &str) -> Result<InputContent, String> {
    let catalog = labels();
    let row = &catalog[key];
    let template = catalog["template"]
        .as_str()
        .ok_or("快捷创建模板不可用")?
        .replace("{request}", row["request"].as_str().ok_or("快捷创建内容不可用")?)
        .replace("{goal}", "{{goal}}");
    let item = json!({"promptTemplate":template,"variables":[{"key":"goal","label":row["field"],"type":"input","required":true}]});
    let insert = scenario_content::content(&item, "")?;
    let mut prefix = original.text().to_string();
    if !prefix.is_empty() {
        prefix.push('\n');
    }
    let offset = prefix.len();
    prefix.push_str(insert.text());
    let mut result = InputContent::new(prefix);
    for span in original.tokens() {
        result = result.with_token(span.range(), span.token().clone()).map_err(|e| e.to_string())?;
    }
    for span in insert.tokens() {
        let r = span.range();
        result = result
            .with_token(r.start + offset..r.end + offset, span.token().clone())
            .map_err(|e| e.to_string())?;
    }
    Ok(result)
}
impl Workspace {
    pub(crate) fn quick_create(
        &mut self,
        key: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let input =
            self.displayed_topic().and_then(|id| self.bot_input(id)).unwrap_or_else(|| self.draft.clone());
        let content = append(input.read(cx).content(), key)?;
        let end = content.text().len();
        if input == self.draft {
            self.set_draft_content(content, w, cx);
        } else {
            input.update(cx, |field, cx| field.set_value(content, w, cx));
        }
        input.update(cx, |field, cx| {
            field.set_selected_range(end..end, cx);
            field.focus(w, cx);
        });
        cx.notify();
        Ok(())
    }
}
pub(crate) fn group_menu(mut menu: PopupMenu, owner: WeakEntity<Workspace>, topic: i32) -> PopupMenu {
    for (key, icon, title, detail) in actions() {
        let owner = owner.clone();
        let row =
            PopupMenuItem::element(move |_, cx| {
                h_flex()
                    .id(key)
                    .role(Role::MenuItem)
                    .aria_label(title)
                    .gap_2()
                    .child(Icon::from(icon.clone()).size_4())
                    .child(v_flex().min_w_0().child(div().text_sm().child(title)).child(
                        div().truncate().text_xs().text_color(cx.theme().muted_foreground).child(detail),
                    ))
            });
        menu = menu.item(row.on_click(move |_, w, cx| {
            let _ = owner.update(cx, |s, cx| {
                if s.displayed_topic() == Some(topic) {
                    if let Err(error) = s.quick_create(key, w, cx) {
                        s.bots.error = Some(error);
                        cx.notify();
                    }
                }
            });
        }));
    }
    menu.min_w(px(288.)).max_h(px(420.)).scrollable(true)
}
