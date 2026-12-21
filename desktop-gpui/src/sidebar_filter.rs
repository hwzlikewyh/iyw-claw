use crate::{appearance::{Colors, Preferences}, service::Conversation, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{
        button::{Button as Trigger, ButtonVariants}, checkbox::Checkbox,
        h_flex, popover::{Popover, PopoverState}, v_flex, Icon,
    },
    prelude::FluentBuilder,
    *,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PERIOD_REFRESH: Duration = Duration::from_secs(60);
const DAY_MS: i64 = 86_400_000;
const WEEK: i64 = 7;
const MONTH: i64 = 30;
const WIDTH: f32 = 20.;
const MARGIN: f32 = 8.;

#[derive(Default, Copy, Clone, PartialEq)]
enum Period {
    #[default]
    All,
    Today,
    Week,
    Month,
}

#[derive(Default)]
pub(crate) struct Filters {
    status: Option<&'static str>,
    period: Period,
    timer: Option<Task<()>>,
}

impl Filters {
    fn active(&self) -> bool {
        self.has_status() || self.period != Period::All
    }

    pub(crate) fn has_status(&self) -> bool {
        self.status.is_some()
    }

    pub(crate) fn cutoff(&self) -> Option<i64> {
        let days = match self.period {
            Period::All => return None,
            Period::Today => return crate::relative_time::local_midnight(),
            Period::Week => WEEK,
            Period::Month => MONTH,
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        Some(now.as_millis() as i64 - days * DAY_MS)
    }

    pub(crate) fn includes(&self, chat: &Conversation, cutoff: Option<i64>) -> bool {
        self.status.is_none_or(|status| chat.status == status)
            && cutoff.is_none_or(|start| {
                crate::relative_time::MessageTime::parse(&chat.updated_at, false)
                    .is_some_and(|time| time.millis >= start)
            })
    }

    pub(crate) fn empty_text(&self, fallback: &'static str) -> &'static str {
        if self.active() { "未找到匹配的会话" } else { fallback }
    }
}

impl Workspace {
    pub(crate) fn sync_filter_timer(&mut self, cx: &mut Context<Self>) {
        let filters = &mut self.tree.filters;
        if !self.visible || filters.period == Period::All {
            filters.timer = None;
            return;
        }
        if filters.timer.is_some() { return; }
        filters.timer = Some(cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(PERIOD_REFRESH).await;
                if view.update(cx, |s, cx| {
                    s.rebuild_tree();
                    cx.notify();
                }).is_err() { break; }
            }
        }));
        self.rebuild_tree();
    }

    pub(super) fn reset_sidebar_filters(&mut self, cx: &mut Context<Self>) {
        if self.tree.filters.active() {
            self.tree.filters = Filters::default();
            self.rebuild_tree();
            cx.notify();
        }
    }

    pub(super) fn set_show_completed(&mut self, checked: bool, w: &mut Window, cx: &mut Context<Self>) {
        let mut prefs = Preferences::selected(cx);
        if prefs.sidebar.show_completed != checked {
            prefs.sidebar.show_completed = checked;
            self.apply_preferences(prefs, w, cx);
        }
    }

    pub(super) fn sidebar_filter(&self, cx: &Context<Self>) -> Popover {
        let c = Colors::get(cx);
        let active = self.tree.filters.active();
        let owner = cx.weak_entity();
        let visibility = owner.clone();
        let trigger = Trigger::new("sidebar-filter-trigger")
            .ghost().relative().size(px(28.)).rounded(px(8.))
            .accessibility_label("筛选会话")
            .tooltip(if active { "筛选会话 · 已启用" } else { "筛选会话" })
            .icon(crate::sidebar_controls::icon(include_bytes!("../assets/sidebar/ListFilter.svg"), 14.))
            .when(active, |b| b.bg(c.primary.opacity(0.1)).text_color(c.primary_text())
                .child(div().absolute().right_1().top_1().size_1().rounded_full().bg(c.primary)));
        Popover::new("sidebar-filter")
            .anchor(Anchor::TopRight)
            .appearance(false)
            .offset(px(4.))
            .trigger(trigger)
            .on_open_change(move |open, _, cx| {
                let _ = visibility.update(cx, |s, cx| {
                    s.show_web_layers(!open && s.dialog_count == 0, cx);
                });
            })
            .content(move |_, w, cx| {
                let Some(workspace) = owner.upgrade() else { return div().into_any_element() };
                let panel = workspace.read(cx).filter_panel(owner.clone(), w, cx);
                crate::control_motion::reveal(panel, w, cx)
            })
    }

    fn filter_panel(&self, owner: WeakEntity<Self>, w: &Window, cx: &Context<PopoverState>) -> Div {
        let c = Colors::get(cx);
        let state = &self.tree.filters;
        let popup = cx.weak_entity();
        let close = c.button("close-filter", "关闭筛选", Icon::from(IconName::X).size_3())
            .size_6().rounded_full()
            .on_click(move |_, w, cx| { let _ = popup.update(cx, |p, cx| p.dismiss(w, cx)); });
        let title = h_flex().justify_between().pl_2().pb_2()
            .child(div().text_xs().font_weight(FontWeight::MEDIUM).child("筛选会话")).child(close);
        let columns = self.filter_columns(owner.clone(), c);
        let check_owner = owner.clone();
        let content = v_flex().id("sidebar-filter-scroll")
            .max_h(w.viewport_size().height - px(2. * MARGIN) - w.rem_size()).overflow_y_scroll()
            .child(title)
            .child(columns)
            .when(!state.has_status(), |v| v.child(
                div().mt_2().px_2().pt_3().border_t_1().border_color(c.border)
                    .child(Checkbox::new("filter-show-completed")
                        .label("显示已完成会话").accessibility_label("显示已完成会话")
                        .checked(self.tree.options.show_completed)
                        .on_click(move |checked, w, cx| {
                            let _ = check_owner.update(cx, |s, cx| s.set_show_completed(*checked, w, cx));
                        })),
            ))
            .child(
                row("重置筛选", c).mt_2().gap_2().disabled(!state.active())
                    .styles(|v| v.disabled(|s| s.opacity(0.5)))
                    .child(Icon::from(IconName::RotateCcw).size_3p5()).child("重置筛选")
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |s, cx| s.reset_sidebar_filters(cx));
                    }),
            );
        crate::composer_dropdown::surface(cx).p_2()
            .w((w.rem_size() * WIDTH).min(w.viewport_size().width - px(2. * MARGIN)))
            .text_color(c.foreground).child(content)
    }

    fn filter_columns(&self, owner: WeakEntity<Self>, c: Colors) -> Div {
        let filters = &self.tree.filters;
        let mut status = column("状态", c);
        for (key, label) in [
            (None, "全部状态"), (Some("in_progress"), "进行中"),
            (Some("pending_review"), "待复查"), (Some("completed"), "已完成"),
            (Some("cancelled"), "已取消"),
        ] {
            let owner = owner.clone();
            let button = option(label, filters.status == key, c)
                .on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.tree.filters.status = key;
                        s.rebuild_tree();
                        cx.notify();
                    });
                });
            status = status.child(button);
        }
        let mut dates = column("更新时间", c).border_l_1().border_color(c.border);
        for (period, label) in [
            (Period::All, "全部时间"), (Period::Today, "今天"),
            (Period::Week, "最近 7 天"), (Period::Month, "最近 30 天"),
        ] {
            let owner = owner.clone();
            let button = option(label, filters.period == period, c)
                .on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.tree.filters.period = period;
                        s.sync_filter_timer(cx);
                        s.rebuild_tree();
                        cx.notify();
                    });
                });
            dates = dates.child(button);
        }
        h_flex().items_stretch().child(status).child(dates)
    }
}

fn column(title: &'static str, c: Colors) -> Stateful<Div> {
    v_flex().id(title).role(Role::RadioGroup).aria_label(title)
        .flex_1().min_w_0().px_1().gap_0p5()
        .child(div().px_2().pb_1().text_size(rems(0.6875)).line_height(rems(1.))
            .text_color(c.muted_fg).child(title))
}

fn row(label: &'static str, c: Colors) -> Button {
    Button::new(label).accessibility_label(label)
        .w_full().min_w_0().min_h(rems(2.)).px_2().rounded(rems(0.625))
        .flex().items_center().justify_start().gap_1().text_xs().line_height(rems(1.125))
        .hover(move |v| v.bg(c.muted)).active(move |v| v.bg(c.primary.opacity(0.12)))
        .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
}

fn option(label: &'static str, selected: bool, c: Colors) -> Button {
    row(label, c).role(Role::RadioButton).aria_toggled(selected.into())
        .when(selected, |v| v.bg(c.primary.opacity(0.09)).font_weight(FontWeight::MEDIUM))
        .child(div().min_w_0().flex_1().child(label))
        .when(selected, |v| v.child(Icon::from(IconName::Check).size_3().text_color(c.primary_text())))
}
