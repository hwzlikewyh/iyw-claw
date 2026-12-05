use super::*;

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
            self.next = None;
        }
        cx.notify();
    }
    fn calendar_days(&self, cx: &Context<Self>) -> Div {
        let mut body = v_flex();
        if let Schedule::Weekly(day) = self.cadence {
            let mut days = h_flex().gap_1();
            for (n, label) in [
                (1, "一"),
                (2, "二"),
                (3, "三"),
                (4, "四"),
                (5, "五"),
                (6, "六"),
                (0, "日"),
            ] {
                days = days.child(
                    self.button(label, label, cx)
                        .when(day & (1 << n) != 0, |b| b.bg(Colors::get(cx).muted))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            let next = day ^ (1 << n);
                            if next == 0 {
                                return;
                            }
                            s.cadence = Schedule::Weekly(next);
                            s.schedule_changed(w, cx);
                        })),
                );
            }
            body = body.child(days);
        }
        if let Schedule::Monthly(day) = self.cadence {
            let mut days = h_flex().flex_wrap().gap_1();
            for n in 1..=31 {
                days = days.child(
                    gpui_kit::base::Button::new(("day", n as usize))
                        .child(n.to_string())
                        .size(px(28.))
                        .when(n == day, |b| b.bg(Colors::get(cx).muted))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.cadence = Schedule::Monthly(n);
                            s.schedule_changed(w, cx);
                        })),
                );
            }
            body = body.child(days);
        }
        body
    }
    fn cadence_choices(&self, cx: &Context<Self>) -> Div {
        let mut kinds = h_flex().flex_wrap().gap_2();
        for (label, kind) in [
            ("每天", Schedule::Daily),
            ("工作日", Schedule::Weekdays),
            ("周末", Schedule::Weekends),
            ("每周", Schedule::Weekly(2)),
            ("每月", Schedule::Monthly(1)),
            ("自定义", Schedule::Custom),
        ] {
            kinds = kinds.child(
                self.button(label, label, cx)
                    .when(
                        std::mem::discriminant(&self.cadence) == std::mem::discriminant(&kind),
                        |b| b.bg(Colors::get(cx).muted),
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.cadence = kind;
                        s.schedule_changed(w, cx);
                    })),
            );
        }
        kinds
    }
    pub(super) fn schedule_view(&self, cx: &Context<Self>) -> Div {
        let kinds = self.cadence_choices(cx);
        let mut body = v_flex().gap_3().child(text("运行计划")).child(kinds);
        body = if self.cadence == Schedule::Custom {
            body.child(
                Input::new(&self.cron)
                    .aria_label("Cron 运行计划")
                    .disabled(self.busy),
            )
        } else {
            body.child(
                Input::new(&self.time)
                    .aria_label("运行时间 HH:mm")
                    .disabled(self.busy),
            )
        };
        body = body.child(self.calendar_days(cx));
        body.child(
            div()
                .text_xs()
                .text_color(Colors::get(cx).muted_fg)
                .child(text(format!("时区：{}", self.timezone))),
        )
        .child(
            div().text_xs().child(text(
                self.next
                    .as_ref()
                    .map(|n| format!("下次运行：{}", records::date(&json!(n))))
                    .unwrap_or_else(|| "请填写有效的运行计划".into()),
            )),
        )
    }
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
