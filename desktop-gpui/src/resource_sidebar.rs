use super::*;
use gpui_kit::component::Sizable;
#[path = "resource_sidebar_row.rs"]
mod row;

pub(super) const PAGE_LIMIT: usize = 50;
pub(super) struct Sidebar {
    pub(super) conversation: i32,
    pub(super) folder: Option<i32>,
    root: Option<PathBuf>,
    agents: std::collections::HashMap<String, String>,
}

impl Workspace {
    pub(crate) fn artifact_sidebar(&self, w: &mut Window, cx: &mut Context<Self>) -> Option<AnyView> {
        let api = self.api.clone()?;
        let owner = cx.weak_entity();
        let sidebar = Sidebar {
            conversation: self.selected.as_ref()?.id,
            folder: self.project.as_ref().map(|p| p.id),
            root: self.project.as_ref().map(|p| PathBuf::from(&p.path)),
            agents: self.agents.iter().map(|a| (a.agent_type.clone(), a.name.clone())).collect(),
        };
        Some(cx.new(|cx| Resources::new((api, owner, vec![], Some(sidebar)), w, cx)).into())
    }
}

impl Resources {
    pub(super) fn sidebar_view(&self, side: &Sidebar, cx: &mut Context<Self>) -> Div {
        let colors = Colors::get(cx);
        let ready = !self.loading && self.error.is_none() && self.items.total > 0;
        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(colors.panel)
            .child(self.filters(side.conversation, cx))
            .children(self.operations.read(cx).feedback(cx))
            .when(ready, |v| v.child(self.group_list(side, cx)).child(self.page_bar(cx)))
            .when(!ready, |v| v.child(self.empty_list(cx)))
    }

    fn filters(&self, current: i32, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let tabs = [(current, "当前会话"), (0, "全部成果")].map(|(id, label)| {
            Button::new(label)
                .ghost()
                .flex_1()
                .h_7()
                .rounded_md()
                .px_2()
                .text_xs()
                .text_color(c.muted_fg)
                .font_weight(FontWeight::MEDIUM)
                .when(self.session == id, |b| b.bg(c.background).text_color(c.foreground).shadow_sm())
                .label(label)
                .accessibility_label(label)
                .on_click(cx.listener(move |s, _, _, cx| {
                    if s.session == id {
                        return;
                    }
                    s.debounce = None;
                    s.session = id;
                    s.page = 1;
                    s.load(false, cx);
                }))
        });
        let refresh = Button::new("sidebar-refresh")
            .ghost()
            .size_6()
            .icon(Icon::from(IconName::RefreshCw).size_3p5())
            .accessibility_label("刷新成果")
            .tooltip("刷新成果")
            .disabled(self.loading || self.refreshing)
            .on_click(cx.listener(|s, _, _, cx| s.load(true, cx)));
        let query = Input::new(&self.query)
            .small()
            .aria_label("搜索成果")
            .h_7()
            .rounded_md()
            .text_xs()
            .prefix(Icon::from(IconName::Search).size_3p5().text_color(c.muted_fg));
        v_flex()
            .p_2()
            .gap_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(c.border)
            .child(h_flex().h_7().gap_1().children(tabs).child(refresh))
            .child(query)
    }

    fn empty_list(&self, cx: &Context<Self>) -> Div {
        let (label, icon) = if self.loading {
            ("正在加载成果...", IconName::LoaderCircle)
        } else if self.error.is_some() {
            ("无法加载任务成果", IconName::CircleAlert)
        } else if !self.query.read(cx).value().trim().is_empty() {
            ("没有匹配的成果", IconName::PackageOpen)
        } else if self.session > 0 {
            ("当前会话暂无成果", IconName::PackageOpen)
        } else {
            ("当前工作区暂无成果", IconName::PackageOpen)
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .text_color(Colors::get(cx).muted_fg)
            .text_sm()
            .gap_2()
            .child(Icon::from(icon).size_6())
            .child(label)
            .when(self.error.is_some(), |v| {
                v.child(
                    Button::new("retry-sidebar")
                        .outline()
                        .small()
                        .label("重试")
                        .on_click(cx.listener(|s, _, _, cx| s.load(false, cx))),
                )
            })
    }

    fn page_bar(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let total = self.items.total;
        let pages = total.div_ceil(PAGE_LIMIT).max(1);
        let start = (self.page - 1) * PAGE_LIMIT + 1;
        let end = (self.page * PAGE_LIMIT).min(total);
        let control = |previous: bool| {
            let (label, icon) =
                if previous { ("上一页", IconName::ChevronLeft) } else { ("下一页", IconName::ChevronRight) };
            let page = if previous { self.page.saturating_sub(1).max(1) } else { (self.page + 1).min(pages) };
            Button::new(label)
                .ghost()
                .size_6()
                .icon(Icon::from(icon).size_3p5())
                .tooltip(label)
                .accessibility_label(label)
                .disabled(page == self.page || self.refreshing)
                .on_click(cx.listener(move |s, _, _, cx| {
                    s.page = page;
                    s.load(false, cx);
                }))
        };
        h_flex()
            .flex_shrink_0()
            .px_3()
            .py_2()
            .gap_2()
            .border_t_1()
            .border_color(c.border)
            .text_size(px(11.))
            .text_color(c.muted_fg)
            .child(div().min_w_0().flex_1().truncate().child(format!("显示第 {start}-{end} 项，共 {total} 项")))
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap_1()
                    .child(control(true))
                    .child(format!("第 {}/{pages} 页", self.page))
                    .child(control(false)),
            )
    }

    fn group_list(&self, side: &Sidebar, cx: &mut Context<Self>) -> impl IntoElement {
        let mut groups: Vec<(i32, Vec<&Item>)> = Vec::new();
        for item in &self.items.items {
            let id = item.artifact.conversation_id;
            if let Some((_, group)) = groups.iter_mut().find(|g| g.0 == id) {
                group.push(item);
            } else {
                groups.push((id, vec![item]));
            }
        }
        let mut body = v_flex().p_2().min_w_0().gap_3();
        for (_, group) in groups {
            let mut rows = v_flex().min_w_0().gap_1();
            if self.session == 0 {
                let item = group[0];
                let title =
                    item.artifact.conversation_title.as_deref().filter(|v| !v.is_empty()).unwrap_or("未命名会话");
                let agent = item.agent_type.as_ref().and_then(|key| side.agents.get(key));
                let count = agent.map_or_else(|| group.len().to_string(), |a| format!("{a} · {}", group.len()));
                rows = rows.child(
                    h_flex()
                        .min_w_0()
                        .px_1()
                        .gap_2()
                        .text_xs()
                        .text_color(Colors::get(cx).muted_fg)
                        .child(div().flex_1().truncate().child(title.to_owned()))
                        .child(count),
                );
            }
            body = body.child(rows.children(group.into_iter().map(|item| self.panel_row(item, None, cx))));
        }
        div().id(("sidebar-results", self.page)).min_h_0().flex_1().overflow_y_scroll().child(body)
    }
}
