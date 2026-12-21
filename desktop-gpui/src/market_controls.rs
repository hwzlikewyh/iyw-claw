use crate::choice_menu::ChoiceMenu;
use super::*;
use std::collections::BTreeSet;

impl Market {
    pub(super) fn toolbar(&self, total: usize, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mobile = self.layout.mobile;
        let height = px(if mobile { 44. } else { 36. });
        let label = if self.section == "connectors" { "搜索连接器" } else { SEARCH };
        let search = Input::new(&self.query)
            .aria_label(label)
            .h(height)
            .rounded_md()
            .bg(c.background)
            .prefix(Icon::from(IconName::Search).size_4().text_color(c.muted_fg))
            .cleanable(true);
        let quick =
            div().id("market-quick-pages").ml_auto().min_w_0().max_w_full().child(self.pages(total, true, cx));
        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap_3()
            .my(px(18.))
            .when(self.inventory.is_some() && self.section != "connectors", |v| v.child(self.browse_button(cx)))
            .child(
                div()
                    .when(mobile, |v| v.w_full())
                    .when(!mobile, |v| v.min_w(px(170.)).max_w(px(330.)).flex_1())
                    .child(search),
            )
            .when(self.section != "connectors" || self.inventory.is_none(), |v| v.child(self.source_menu(cx)))
            .when(self.section == "plugins" || (self.section == "skills" && self.inventory.is_none()), |v| v.child(self.category_menu(cx)))
            .child(
                Button::new("refresh-market")
                    .ghost()
                    .size(height)
                    .rounded_md()
                    .icon(Icon::from(IconName::RefreshCw).size_4())
                    .accessibility_label("刷新")
                    .tooltip("刷新")
                    .disabled(self.refreshing() || self.reference.busy())
                    .on_click(cx.listener(|s, _, _, cx| s.refresh_view(cx))),
            )
            .when(!self.local_inventory(), |v| v.child(quick))
    }
    fn sources(&self) -> Vec<(String, String)> {
        let mut choices = vec![(String::new(), "所有来源".to_string())];
        if self.section != "connectors" {
            choices.extend(
                [("official", "平台提供"), ("user", "开发者发布"), ("organization", "组织内部")]
                    .map(|(key, label)| (key.to_string(), label.to_string())),
            );
        }
        if matches!(self.section, "skills" | "plugins") {
            choices.push(("installed".into(), "已安装".into()));
            if self.section == "skills" { choices.push(("enabled".into(), "已启用".into())); }
            choices.push(("needs_update".into(), "有可用更新".into()));
        }
        if matches!(self.section, "all" | "connectors") {
            let providers: BTreeSet<_> = self
                .items
                .iter()
                .filter(|i| i.section == "connectors")
                .map(|i| (&i.source, &i.source_name))
                .collect();
            choices.extend(providers.into_iter().map(|(id, name)| (id.clone(), name.clone())));
        }
        choices
    }
    fn source_menu(&self, cx: &Context<Self>) -> AnyElement {
        let choices = self.sources();
        let current = self.source.clone();
        let label = choices.iter().find(|(k, _)| k == &current).map_or("所有来源", |(_, v)| v.as_str()).to_owned();
        let owner = cx.weak_entity();
        Button::new("market-source")
            .outline()
            .rounded_md()
            .h(px(if self.layout.mobile { 44. } else { 36. }))
            .px_3()
            .text_sm()
            .tooltip(format!("发布来源 · {label}"))
            .label(label)
            .accessibility_label("发布来源")
            .dropdown_caret(true)
            .choices("发布来源", move |menu| {
                for (id, label) in &choices {
                    let owner = owner.clone();
                    let icon = match id.as_str() {
                        "" => IconName::Layers,
                        "official" => IconName::ShieldCheck,
                        "user" => IconName::UserRound,
                        "organization" => IconName::Building2,
                        "installed" => IconName::PackageCheck,
                        "enabled" => IconName::CircleCheck,
                        "needs_update" => IconName::CircleArrowUp,
                        _ => IconName::Plug,
                    };
                    let key = id.clone();
                    menu.option(label.clone(), *id == current, move |w, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            if matches!(key.as_str(), "enabled" | "installed") {
                                return s.open_inventory(&key, w, cx);
                            }
                            s.leave_inventory(cx);
                            s.source = key.clone();
                            s.filtered=None;
                            s.page = 1;
                            s.scroll.set_offset(Point::default());
                            cx.notify();
                        });
                    }).icon(icon);
                }
            })
            .into_any_element()
    }
    fn category_menu(&self, cx: &Context<Self>) -> AnyElement {
        let current = self.category.clone();
        let categories: BTreeSet<_> = self
            .items
            .iter()
            .filter(|i| i.section == self.section && !i.category.is_empty())
            .map(|i| i.category.clone())
            .collect();
        let owner = cx.weak_entity();
        let title = if current.is_empty() { "筛选" } else { item::category_label(&current) };
        Button::new("market-filter")
            .outline()
            .small()
            .rounded_md()
            .h(px(if self.layout.mobile { 44. } else { 36. }))
            .max_w(rems(12.))
            .icon(IconName::SlidersHorizontal)
            .tooltip(if current.is_empty() { "全部分类".to_owned() } else { format!("筛选分类 · {title}") })
            .label(title.to_owned())
            .accessibility_label("筛选分类")
            .choices("筛选分类", move |menu| {
                for key in std::iter::once(String::new()).chain(categories.iter().cloned()) {
                    let label = if key.is_empty() { "全部分类".to_owned() } else { item::category_label(&key).to_owned() };
                    let owner = owner.clone();
                    menu.option(label, current == key, move |_, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.category = key.clone();
                            s.filtered=None;
                            s.page = 1;
                            s.scroll.set_offset(Point::default());
                            cx.notify();
                        });
                    });
                }
            })
            .into_any_element()
    }
    pub(super) fn market_action(&mut self, action: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        if self.section != "all" {
            if action == "installed" {
                self.open_inventory(action, w, cx);
            } else {
                self.navigate(&format!("section={}&action={action}", self.section), w, cx);
            }
            return;
        }
        let market = cx.weak_entity();
        let _ = self.owner.update(cx, |workspace, cx| {
            let body = cx.new(|_| ChooseType { market, action, modal: None });
            let content = body.clone();
            let modal = workspace.open_native_dialog(
                (
                    crate::motion::DialogLayout::Standard,
                    "选择能力类型",
                    std::rc::Rc::new(move |_, _| content.clone().into_any_element()),
                    std::rc::Rc::new(|_| true),
                ),
                w,
                cx,
            );
            body.update(cx, |dialog, _| dialog.modal = Some(modal.downgrade()));
        });
    }
}
struct ChooseType {
    market: WeakEntity<Market>,
    action: &'static str,
    modal: Option<WeakEntity<crate::native_dialog::NativeDialog>>,
}
impl Render for ChooseType {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut actions = h_flex().gap_3().flex_wrap();
        for (key, label) in SECTIONS.into_iter().skip(1) {
            actions = actions.child(Button::new(key).outline().h_9().px_3().rounded_full().label(label).on_click(cx.listener(
                move |s, _, w, cx| {
                    s.close(w, cx);
                    let _ = s
                        .market
                        .update(cx, |m, cx| {
                            m.change_section(key, w, cx);
                            m.market_action(s.action, w, cx);
                        });
                },
            )));
        }
        v_flex()
            .relative().p_6().gap_6()
            .child(div().pr_10().text_lg().font_weight(FontWeight::MEDIUM).child("选择能力类型"))
            .child(
                Button::new("close-type")
                    .absolute().right_4().top_4().ghost().rounded_full().size_8().tooltip("关闭")
                    .icon(crate::sidebar_controls::icon(include_bytes!("../assets/dialog/X.svg"), 16.))
                    .accessibility_label("关闭")
                    .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(Colors::get(cx).muted_fg)
                    .child("技能、连接器和插件分别管理，选择要操作的类型。"),
            )
            .child(actions)
    }
}
impl ChooseType {
    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(dialog) = &self.modal {
            crate::native_dialog::NativeDialog::dismiss(dialog, w, cx);
        }
    }
}
