use crate::choice_menu::ChoiceMenu;
use super::*;
use batch::Action;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    Disableable, IconName, Sizable,
};
use gpui_kit::prelude::FluentBuilder;

#[derive(Clone, Copy)]
enum Filter {
    Project,
    Agent,
    Status,
    Batch,
}
impl Filter {
    fn label(self) -> &'static str {
        match self {
            Self::Project => "项目",
            Self::Agent => "智能体",
            Self::Status => "状态",
            Self::Batch => "设为状态…",
        }
    }
}
impl Manager {
    fn options(&self, f: Filter) -> Vec<(String, String)> {
        let mut options = match f {
            Filter::Project => vec![(String::new(), "全部项目".into())],
            Filter::Agent => vec![(String::new(), "全部智能体".into())],
            Filter::Status => vec![(String::new(), "全部状态".into())],
            Filter::Batch => vec![],
        };
        match f {
            Filter::Project => options.extend(
                self.folders
                    .iter()
                    .filter(|p| p.kind != "chat")
                    .map(|p| (p.project.id.to_string(), p.project.name.clone())),
            ),
            Filter::Agent => {
                options.extend(
                    labels::AGENTS
                        .iter()
                        .map(|(k, v)| (k.to_string(), v.to_string())),
                );
                for key in self
                    .agents
                    .iter()
                    .map(|(id, _)| id)
                    .chain(self.rows.iter().map(|r| &r.chat.agent_type))
                {
                    if !options.iter().any(|(existing, _)| existing == key) {
                        options.push((key.clone(), self.agent_name(key).into()));
                    }
                }
            }
            _ => options.extend(
                labels::STATES
                    .iter()
                    .map(|(k, v, _)| (k.to_string(), v.to_string())),
            ),
        }
        options
    }
    fn menu(&self, f: Filter, cx: &Context<Self>) -> AnyElement {
        let key = match f {
            Filter::Project => self.project.map(|p| p.to_string()),
            Filter::Agent => self.agent.clone(),
            Filter::Status => self.status.clone(),
            Filter::Batch => None,
        }
        .unwrap_or_default();
        let options = self.options(f);
        let batch = matches!(f, Filter::Batch);
        let label = options
            .iter()
            .find(|(v, _)| v == &key)
            .map(|(_, l)| l.clone())
            .unwrap_or_default();
        let trigger = Button::new(f.label())
            .small()
            .accessibility_label(f.label())
            .when(batch, |b| {
                b.ghost().size(px(32.)).icon(IconName::ChevronDown).tooltip(f.label())
            })
            .when(!batch, |b| {
                b.outline()
                    .h(px(36.))
                    .w(px(144.))
                    .rounded(px(26.))
                    .px(px(12.))
                    .bg(Colors::get(cx).field())
                    .border_color(Colors::get(cx).border)
                    .justify_between()
                    .label(label)
                    .dropdown_caret(true)
            })
            .disabled(self.pending || batch && (self.query.is_some() || self.selected.is_empty()));
        let owner = cx.weak_entity();
        trigger
            .choices(f.label(), move |menu| {
                for (value, label) in &options {
                    let owner = owner.clone();
                    let value = value.clone();
                    menu.option(label.clone(), !batch && value == key, move |w, cx| {
                        let _ = owner.update(cx, |s, cx| s.apply_filter(f, &value, w, cx));
                    });
                }
            })
            .into_any_element()
    }
    fn apply_filter(&mut self, f: Filter, value: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let pick = (!value.is_empty()).then(|| value.to_string());
        match f {
            Filter::Project => self.project = value.parse().ok(),
            Filter::Agent => self.agent = pick,
            Filter::Status => self.status = pick,
            Filter::Batch => {
                if let Some((key, _, _)) = labels::STATES.iter().find(|(k, _, _)| *k == value) {
                    self.run(Action::Status(key), self.targets(), w, cx);
                }
                return;
            }
        }
        self.filter_changed(cx);
    }
    pub(super) fn filters(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let focus = self.input.read(cx).focus_handle(cx).is_focused(w);
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                div().flex_1().min_w(px(160.)).child(Styled::h(
                    Input::new(&self.input)
                        .focus_bordered(false)
                        .cleanable(true)
                        .prefix(gpui_kit::component::Icon::from(IconName::Search).size_4().text_color(c.muted_fg))
                        .rounded(px(26.))
                        .bg(c.field())
                        .border_color(c.border)
                        .when(focus, |f| {
                            f.border_color(c.primary).shadow(vec![BoxShadow::new(
                                px(0.),
                                px(0.),
                                c.primary.opacity(0.5).into(),
                            )
                            .spread_radius(px(3.))])
                        })
                        .px(px(12.))
                        .aria_label(QUERY_HINT)
                        .disabled(self.pending),
                    px(36.),
                )),
            )
            .when(self.scope.is_none(), |s| {
                s.child(self.menu(Filter::Project, cx))
            })
            .child(self.menu(Filter::Agent, cx))
            .child(self.menu(Filter::Status, cx))
    }
    pub(super) fn toolbar(&self, cx: &Context<Self>) -> Div {
        let count = self.targets().len();
        let disabled = self.pending || self.query.is_some() || count == 0;
        let mut row = h_flex().flex_wrap().gap_2().child(
            div()
                .mr_auto()
                .text_xs()
                .text_color(Colors::get(cx).muted_fg)
                .child(text(format!("已选 {count} 条"))),
        );
        for (label, icon, action) in [
            (
                "置顶所选",
                include_bytes!("../assets/dialog/Pin.svg").as_slice(),
                Action::Pin(true),
            ),
            (
                "标记完成",
                include_bytes!("../assets/account/Check.svg").as_slice(),
                Action::Status("completed"),
            ),
        ] {
            row = row.child(
                Button::new(label)
                    .ghost()
                    .small().h_8().px_3().rounded_full()
                    .label(label)
                    .icon(crate::sidebar_controls::icon(icon, 14.))
                    .accessibility_label(label)
                    .disabled(disabled)
                    .on_click(cx.listener(move |s, _, w, cx| s.run(action, s.targets(), w, cx))),
            );
        }
        row.child(self.menu(Filter::Batch, cx))
            .child(
                Button::new("manager-delete")
                    .ghost()
                    .small().h_8().px_3().rounded_full()
                    .icon(crate::sidebar_controls::icon(
                        include_bytes!("../assets/dialog/Trash2.svg"),
                        14.,
                    ))
                    .label("删除")
                    .accessibility_label("删除")
                    .text_color(Colors::get(cx).danger())
                    .disabled(disabled)
                    .on_click(cx.listener(|s, _, w, cx| s.confirm_delete(w, cx))),
            )
            .child(
                Button::new("manager-refresh")
                    .ghost()
                    .small()
                    .size(px(32.))
                    .icon(crate::sidebar_controls::icon(
                        include_bytes!("../assets/account/RefreshCw.svg"),
                        14.,
                    ))
                    .accessibility_label("刷新").tooltip("刷新会话列表")
                    .rounded_full()
                    .loading(self.query.is_some())
                    .disabled(self.pending || self.query.is_some())
                    .on_click(cx.listener(|s, _, _, cx| s.refresh(cx))),
            )
    }
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.catalog_error.is_some() {
            self.catalog(cx);
        }
        self.load(false, cx);
    }
}
