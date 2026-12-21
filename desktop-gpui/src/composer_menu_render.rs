use super::*;
use gpui_kit::base::ElementExt;
use gpui_kit::base::{Scrollbar, ScrollbarMode};

fn shell(cx: &App) -> Div {
    v_flex()
        .p_1()
        .font(crate::dialog_controls::font())
        .rounded(rems(1.125))
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .shadow(vec![
            BoxShadow::new(px(0.), px(25.), black().opacity(0.25))
                .blur_radius(px(50.))
                .spread_radius(px(-12.)),
            BoxShadow::new(px(0.), px(0.), cx.theme().foreground.opacity(0.05)).spread_radius(px(1.)),
        ])
}
impl Render for Menu {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let measured = self.parent_bounds.clone();
        let sections = self.sections(cx);
        let mut rows = v_flex().w_full();
        for section in &sections {
            rows = rows.child(self.root_row(*section, cx));
        }
        let child = self.branch.and_then(|section| {
            let i = sections.iter().position(|s| *s == section)?;
            Some(self.submenu(section, i, w, cx))
        });
        let max_height = (w.viewport_size().height - px(12.)).max(px(36.));
        shell(cx)
            .id("composer-menu-surface")
            .role(Role::Menu)
            .aria_label("添加")
            .w(rems(12.))
            .track_focus(&self.focus)
            .occlude()
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, _| {
                s.previous_pointer = Some(e.position);
            }))
            .capture_key_down(cx.listener(Self::key))
            .on_mouse_down_out(cx.listener(|s, event: &MouseDownEvent, w, cx| {
                if !s.child_bounds.get().is_some_and(|b| b.contains(&event.position)) {
                    s.dismiss(w, cx);
                }
            }))
            .on_prepaint(move |b, _, _| measured.set(b))
            .child(div().id("composer-menu-rows").max_h(max_height).overflow_y_scroll().child(rows))
            .children(child)
    }
}
impl Menu {
    fn root_row(&self, section: Section, cx: &Context<Self>) -> impl IntoElement {
        let accent = cx.theme().accent;
        Button::new(section.label())
            .role(Role::MenuItem)
            .accessibility_label(section.label())
            .w_full()
            .h(rems(2.25))
            .px_3()
            .rounded(rems(0.875))
            .flex()
            .items_center()
            .text_sm()
            .line_height(rems(1.25))
            .gap(if section.has_children() { rems(0.5) } else { rems(0.625) })
            .when(
                self.branch == Some(section)
                    || self.selected == section && self.branch.is_none() && self.keyboard_active(),
                |b| b.bg(accent),
            )
            .hover(move |b| b.bg(accent))
            .child(Icon::from(section.icon()).size(rems(1.)))
            .child(div().flex_1().text_left().child(section.label()))
            .when(section.has_children(), |b| b.child(Icon::from(IconName::ChevronRight).size(rems(1.))))
            .on_hover(cx.listener(move |s, hover: &bool, w, cx| {
                if *hover {
                    s.hover(section, w, cx);
                }
            }))
            .on_click(cx.listener(move |s, _, w, cx| s.activate_root(section, w, cx)))
    }
    fn submenu(&self, section: Section, index: usize, w: &Window, cx: &Context<Self>) -> AnyElement {
        let bounds = self.parent_bounds.get();
        let desired = w.rem_size()
            * match section {
                Section::Skill => 20.,
                Section::Plugin | Section::Connector | Section::Task | Section::Create => 18.,
                Section::Quick => 10.,
                _ => 12.,
            };
        let inset = w.rem_size() * 0.25;
        let right = w.viewport_size().width - bounds.right();
        let left = bounds.left();
        let open_right = right >= desired || (left < desired && right >= left);
        let available = if open_right { right } else { left };
        let width = desired.min(available.max(w.rem_size() * 9.)).min(w.viewport_size().width - inset * 2.);
        let x = if open_right { bounds.right() - inset } else { bounds.left() - width + inset };
        let y = bounds.top() + w.rem_size() * (0.25 + 2.25 * index as f32);
        let panel = self.branch_panel(section, w, cx).w(width);
        let measured = self.child_bounds.clone();
        let layer = panel
            .id("composer-menu-branch")
            .occlude()
            .role(Role::Menu)
            .aria_label(section.label())
            .on_mouse_move(cx.listener(|s, _, _, _| {
                s.hover_generation = s.hover_generation.wrapping_add(1);
            }))
            .on_prepaint(move |b, _, _| measured.set(Some(b)));
        deferred(anchored().position(point(x, y)).snap_to_window_with_margin(Edges::all(px(4.))).child(layer))
            .with_priority(101)
            .into_any_element()
    }
    fn branch_panel(&self, section: Section, w: &Window, cx: &Context<Self>) -> Div {
        let search = !section.placeholder().is_empty();
        let rows = self.visible_rows(section, cx);
        let mut panel = shell(cx);
        if search {
            panel = panel.child(self.search_view(section, cx));
        }
        if section == Section::Connector {
            panel = panel.child(self.connector_note(cx));
        }
        if section == Section::Plugin {
            panel = panel.child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("选用插件的技能或工具，用于本条消息"),
            );
        }
        let reserved = match section {
            Section::Connector => 150.,
            Section::Plugin => 116.,
            _ if search => 52.,
            _ => 8.,
        };
        let max = (w.viewport_size().height - px(12.)).min(w.rem_size() * 32.) - px(reserved);
        let mut items = v_flex()
            .id("composer-choices")
            .min_h_0()
            .max_h(max.max(px(48.)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for (i, item) in rows.iter().enumerate() {
            items = items.child(self.item_view((i, item), cx));
        }
        if rows.is_empty() {
            items = items.child(self.notice(section, cx));
        }
        let overflow = rows.iter().map(|i| if i.detail.is_empty() { 36. } else { 52. }).sum::<f32>()
            * f32::from(w.rem_size())
            / 16.
            > f32::from(max);
        let thumb = cx.theme().muted_foreground.opacity(0.78);
        panel = panel.child(div().relative().child(items.when(overflow, |r| r.pr(rems(0.875)))).when(
            overflow,
            |v| {
                v.child(Scrollbar::vertical(&self.scroll).mode(ScrollbarMode::Always).styles(move |s| {
                    s.track(|t| t.width(px(14.))).thumb(|t| t.width(px(9.)).radius(px(6.)).bg(thumb))
                }))
            },
        ));
        if section == Section::Connector {
            panel = panel.child(self.connector_footer(cx));
        }
        if section == Section::Plugin {
            panel = panel.child(
                div()
                    .flex_shrink_0()
                    .pt_1()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(self.item_view((items::PLUGIN_MARKET_INDEX, &Item::plugin_market()), cx)),
            );
        }
        panel
    }
    fn search_view(&self, section: Section, cx: &Context<Self>) -> Div {
        let colors = cx.theme();
        div().p_1().flex_shrink_0().child(
            h_flex()
                .h(rems(2.25))
                .w_full()
                .rounded_full()
                .border_1()
                .border_color(colors.input)
                .bg(colors.input.opacity(0.3))
                .pl_3()
                .gap_2()
                .child(Icon::from(IconName::Search).size(rems(1.)).text_color(colors.muted_foreground))
                .child(
                    Input::new(&self.query)
                        .appearance(false)
                        .bordered(false)
                        .px_0()
                        .flex_1()
                        .min_w_0()
                        .aria_label(section.placeholder()),
                ),
        )
    }
    pub(super) fn item_view(&self, (i, item): (usize, &Item), cx: &Context<Self>) -> impl IntoElement {
        let accent = cx.theme().accent;
        let action = item.action.clone();
        let connector = matches!(&action, Action::Connector(_));
        let checked = item.checked == Some(true);
        let labels = v_flex()
            .flex_1()
            .min_w_0()
            .child(div().truncate().text_sm().line_height(rems(1.25)).child(item.label.clone()))
            .when(!item.detail.is_empty(), |r| {
                r.child(
                    div()
                        .truncate()
                        .text_xs()
                        .line_height(rems(1.))
                        .text_color(cx.theme().muted_foreground)
                        .child(item.detail.clone()),
                )
            });
        Button::new(("composer-choice", i))
            .role(Role::MenuItem)
            .when(connector, |r| r.role(Role::Switch).aria_toggled(checked.into()))
            .accessibility_label(item.label.clone())
            .disabled(item.disabled || self.saving)
            .w_full()
            .rounded(rems(0.875))
            .flex()
            .items_center()
            .px_3()
            .py_2()
            .gap(rems(0.625))
            .when(self.cursor == Some(i), |r| r.bg(accent))
            .hover(move |r| r.bg(accent))
            .children(self.item_icon(item, cx))
            .child(labels)
            .when(connector, |r| r.child(connectors::switch_track(checked, cx)))
            .when(!connector && checked, |r| r.child(Icon::from(IconName::Check).size(rems(1.))))
            .on_click(cx.listener(move |s, _, w, cx| s.select_action(action.clone(), w, cx)))
    }
    fn notice(&self, section: Section, cx: &Context<Self>) -> Div {
        let data = self.data(section);
        let label = if let Some(error) = &data.error {
            error.as_str()
        } else if data.loading && data.rows.is_none() {
            if section == Section::Plugin {
                "正在读取插件…"
            } else if section == Section::Skill {
                "正在扫描技能目录…"
            } else {
                "加载中…"
            }
        } else if !self.query.read(cx).value().trim().is_empty() {
            if section == Section::Plugin { "没有匹配的插件" } else { "没有匹配的结果" }
        } else {
            match section {
                Section::Quick => "暂无快捷消息",
                Section::Skill => "当前目录没有已启用的技能",
                Section::Connector => "暂无已安装的连接器",
                Section::Plugin => "暂无已安装插件",
                _ => "暂无可用项目",
            }
        };
        v_flex()
            .w_full()
            .py_4()
            .px_3()
            .text_center()
            .items_center()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(div().id("composer-menu-status").role(if data.error.is_some() { Role::Alert } else { Role::Status }).aria_label(label.to_owned()).child(label.to_owned()))
            .when(data.error.is_some(), |p| {
                p.child(
                    Button::new("retry-menu-items")
                        .child("重试")
                        .accessibility_label("重试")
                        .on_click(cx.listener(move |s, _, _, cx| s.load(section, cx))),
                )
            })
    }
}
