use super::*;
use gpui_kit::{assets::IconName, base::Button, component::{ActiveTheme, Icon}};
const WEEK_LENGTH: u16 = 7;
const LAST_DAY: u8 = 31;

pub(super) fn local_zone() -> String {
    system_zone().unwrap_or_else(|| "UTC".into())
}
fn system_zone() -> Option<String> {
    use std::time::SystemTime;
    let gpui_kit::base::Date::Single(Some(day)) =
        gpui_kit::base::Date::Single(Some("1970-01-01".parse().ok()?))
    else {
        return None;
    };
    let reference = day
        .to_datetime("00:00:00".parse().ok()?)
        .in_tz("UTC")
        .ok()?;
    fn local<T: TryFrom<SystemTime>>(_: T) -> Option<T> {
        T::try_from(SystemTime::now()).ok()
    }
    Some(local(reference)?.time_zone().iana_name()?.to_owned())
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Schedule {
    Daily,
    Weekdays,
    Weekends,
    Weekly(u8),
    Monthly(u8),
    Custom,
}
impl Schedule {
    pub(super) fn parse(cron: &str) -> (Self, String) {
        let parts: Vec<_> = cron.split_whitespace().collect();
        if parts.len() != 5 {
            return (Self::Custom, "09:00".into());
        }
        let time = parts[1]
            .parse::<u8>()
            .ok()
            .zip(parts[0].parse::<u8>().ok())
            .filter(|(h, m)| *h < 24 && *m < 60)
            .map(|(h, m)| format!("{h:02}:{m:02}"));
        let Some(time) = time else {
            return (Self::Custom, "09:00".into());
        };
        let kind = match (parts[2], parts[3], parts[4]) {
            ("*", "*", "*") => Self::Daily,
            ("*", "*", "1-5") => Self::Weekdays,
            ("*", "*", "0,6" | "6,0") => Self::Weekends,
            ("*", "*", days) => weekly_days(days).map(Self::Weekly).unwrap_or(Self::Custom),
            (day, "*", "*") => day
                .parse::<u8>()
                .ok()
                .filter(|n| *n >= 1 && *n <= 31)
                .map(Self::Monthly)
                .unwrap_or(Self::Custom),
            _ => Self::Custom,
        };
        (kind, time)
    }
    pub(super) fn cron(self, time: &str) -> Option<String> {
        let (h, m) = time.split_once(':')?;
        let (h, m) = (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?);
        if h > 23 || m > 59 {
            return None;
        }
        let end = match self {
            Self::Daily => "* * *".into(),
            Self::Weekdays => "* * 1-5".into(),
            Self::Weekends => "* * 0,6".into(),
            Self::Weekly(days) => format!(
                "* * {}",
                (0..7)
                    .filter(|d| days & (1 << d) != 0)
                    .map(|d| d.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Monthly(day) => format!("{day} * *"),
            Self::Custom => return None,
        };
        Some(format!("{m} {h} {end}"))
    }
}
impl Editor {
    pub(super) fn schedule_changed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(cron) = self.cadence.cron(&self.time.read(cx).value()) {
            self.cron.update(cx, |s, cx| s.set_value(cron, w, cx));
            self.preview_schedule(cx);
        } else {
            self.preview = None;
            self.next = None;
            if self.cadence == Schedule::Custom {
                self.preview_schedule(cx);
            }
        }
        cx.notify();
    }
    fn weekday_buttons(&self, mask: u8, cx: &Context<Self>) -> impl IntoElement {
        let mut days = div().id("weekly-days").role(Role::Group).aria_label("星期")
            .grid().grid_cols(WEEK_LENGTH).gap_1();
        for (n, label) in [(1, "一"), (2, "二"), (3, "三"), (4, "四"), (5, "五"), (6, "六"), (0, "日")] {
            let selected = mask & (1 << n) != 0;
            let button = self.frequency_button((label, selected), cx)
                .w_full().px_0().accessibility_label(format!("星期{label}"))
                .on_click(cx.listener(move |s, _, w, cx| {
                    let next = mask ^ (1 << n);
                    if next != 0 {
                        s.cadence = Schedule::Weekly(next);
                        s.schedule_changed(w, cx);
                    }
                }));
            days = days.child(button);
        }
        v_flex().gap_1p5().child(caption("星期", cx)).child(days)
    }

    fn month_buttons(&self, day: u8, cx: &Context<Self>) -> impl IntoElement {
        let mut days = div().id("monthly-days").role(Role::Group).aria_label("日期")
            .grid().grid_cols(WEEK_LENGTH).gap_1();
        let c = Colors::get(cx);
        for n in 1..=LAST_DAY {
            let selected = n == day;
            let button = Button::new(("day", n as usize))
                .accessibility_label(format!("每月 {n} 日")).aria_toggled(selected.into())
                .w_full().h_8().rounded_full().text_xs().border_1().border_color(c.border)
                .disabled(self.busy)
                .when(selected, |v| v.bg(c.primary).border_color(c.primary)
                    .text_color(cx.theme().primary_foreground))
                .hover(move |v| v.bg(if selected { c.primary.opacity(0.86) } else { c.muted }))
                .focus_visible(move |v| v.border_color(c.primary))
                .child(n.to_string())
                .on_click(cx.listener(move |s, _, w, cx| {
                    if n != day {
                        s.cadence = Schedule::Monthly(n);
                        s.schedule_changed(w, cx);
                    }
                }));
            days = days.child(button);
        }
        v_flex().gap_1p5().child(caption("日期", cx)).child(days)
    }

    fn frequency_button(&self, (label, active): (&'static str, bool), cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        self.button(label, label, cx).h_8().min_w_0().px_3()
            .aria_toggled(active.into()).border_1().border_color(c.border)
            .when(active, |v| v.bg(c.primary).border_color(c.primary)
                .text_color(cx.theme().primary_foreground))
            .hover(move |v| v.bg(if active { c.primary.opacity(0.85) } else { c.muted }))
    }

    fn cadence_choices(&self, cx: &Context<Self>) -> impl IntoElement {
        let mut kinds = h_flex().id("automation-frequency").role(Role::Group)
            .aria_label("频率").flex_wrap().gap_1p5();
        for (label, kind) in [
            ("每天", Schedule::Daily), ("工作日", Schedule::Weekdays),
            ("周末", Schedule::Weekends), ("每周", Schedule::Weekly(2)),
            ("每月", Schedule::Monthly(1)), ("自定义", Schedule::Custom),
        ] {
            let active = std::mem::discriminant(&self.cadence) == std::mem::discriminant(&kind);
            let button = self.frequency_button((label, active), cx)
                .on_click(cx.listener(move |s, _, w, cx| {
                    if !active {
                        s.cadence = kind;
                        s.schedule_changed(w, cx);
                    }
                }));
            kinds = kinds.child(button);
        }
        kinds
    }

    pub(super) fn schedule_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let field = if self.cadence == Schedule::Custom {
            Input::new(&self.cron).aria_label("Cron 运行计划")
        } else {
            Input::new(&self.time).aria_label("运行时间 HH:mm")
                .prefix(Icon::from(IconName::Clock3).size_4().text_color(c.muted_fg))
        };
        let next = if self.preview.is_some() {
            "正在计算下次运行时间…".to_owned()
        } else if let Some(when) = &self.next {
            format!("下次运行 · {}", records::date(&json!(when)))
        } else {
            "请填写有效的运行计划".into()
        };
        let mut body = v_flex().w_full().min_w_0().gap_3().p_3().rounded(rems(0.875))
            .border_1().border_color(c.border).bg(c.panel.opacity(0.4))
            .child(self.cadence_choices(cx));
        body = match self.cadence {
            Schedule::Weekly(mask) => body.child(self.weekday_buttons(mask, cx)),
            Schedule::Monthly(day) => body.child(self.month_buttons(day, cx)),
            _ => body,
        };
        let label = if self.cadence == Schedule::Custom { "Cron 表达式" } else { "时间" };
        let schedule = body.child(v_flex().gap_1p5().child(caption(label, cx))
            .child(field.h_9().rounded_full().px_3().disabled(self.busy)))
            .child(div().id("next-run").role(Role::Status).text_xs().text_color(c.muted_fg).child(next))
            .child(h_flex().gap_1().text_xs().text_color(c.muted_fg)
                .child(Icon::from(IconName::Globe).size_3p5())
                .child(div().min_w_0().truncate().child(self.timezone.clone())));
        v_flex().w_full().min_w_0().gap_2().child(caption("运行计划", cx)).child(schedule)
    }
}

fn caption(label: &'static str, cx: &App) -> Div {
    div().text_xs().font_weight(FontWeight::MEDIUM).text_color(Colors::get(cx).muted_fg).child(label)
}

fn weekly_days(days: &str) -> Option<u8> {
    let mut mask = 0;
    for day in days.split(',') {
        let day = day.parse::<u8>().ok()?;
        if day > 6 {
            return None;
        }
        mask |= 1 << day;
    }
    (mask != 0).then_some(mask)
}
