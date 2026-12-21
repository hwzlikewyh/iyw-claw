use super::{form, *};
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        Disableable,
    },
};
use serde_json::{json, Value};
use std::collections::HashSet;
#[path = "settings_usage_chart.rs"]
mod chart;
#[path = "settings_usage_tooltip.rs"]
mod tooltip;
#[path = "settings_usage_daily.rs"]
mod daily;
#[path = "settings_usage_sessions.rs"]
mod sessions;
#[path = "settings_usage_summary.rs"]
mod summary;
#[path = "settings_usage_table.rs"]
mod table;
#[path = "settings_usage_view.rs"]
mod view;
const PAGE_SIZE: usize = 10;
const PERIODS: [u32; 5] = [1, 7, 14, 30, 90];
pub(super) struct Usage {
    api: Service,
    days: u32,
    stats: Value,
    dates: Vec<String>,
    rows: Vec<Value>,
    sessions: Vec<Value>,
    session_rows: Vec<(Value, Option<Value>, Option<String>)>,
    page: usize,
    generation: u64,
    page_generation: u64,
    loading: bool,
    page_loading: bool,
    error: Option<String>,
    session_error: Option<String>,
    expanded: HashSet<String>,
    points: bool,
    day_hint: Option<tooltip::Hint>,
    content_width: f32,
    page_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl Usage {
    pub(super) fn new(api: Service, cx: &mut Context<Self>) -> Self {
        let mut s = Self {
            api,
            days: 7,
            stats: Value::Null,
            dates: vec![],
            rows: vec![],
            sessions: vec![],
            session_rows: vec![],
            page: 0,
            generation: 0,
            page_generation: 0,
            loading: false,
            page_loading: false,
            error: None,
            session_error: None,
            expanded: HashSet::new(),
            points: true,
            day_hint: None,
            content_width: 0.,
            page_cancel: Default::default(),
        };
        cx.on_release(|s: &mut Self, _| {
            s.page_cancel
                .store(true, std::sync::atomic::Ordering::Release)
        })
        .detach();
        s.load(cx);
        s
    }
    fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let (generation, days, api) = (self.generation, self.days, self.api.clone());
        self.loading = true;
        self.stats = Value::Null;
        self.rows.clear();
        self.day_hint = None;
        self.session_rows.clear();
        self.page_generation += 1;
        self.page_cancel
            .store(true, std::sync::atomic::Ordering::Release);
        self.error = None;
        self.page = 0;
        self.page_loading = false;
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let stats = api.call::<Value>("get_usage_dashboard", json!({"days":days}));
                    let sessions = api.call::<Vec<Value>>(
                        "list_all_conversations",
                        json!({"includeChildren":true}),
                    );
                    (stats, sessions)
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.loading = false;
                let (dates, start) = calendar(days);
                s.dates = dates;
                match result.0 {
                    Ok(value) => {
                        s.rows = s
                            .dates
                            .iter()
                            .map(|date| {
                                value["dailyRows"]
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .find(|r| r["date"] == *date)
                                    .cloned()
                                    .unwrap_or_else(|| json!({"date":date}))
                            })
                            .collect();
                        s.stats = value;
                    }
                    Err(error) => s.error = Some(error),
                }
                match result.1 {
                    Ok(mut values) => {
                        values.retain(|r| {
                            crate::relative_time::MessageTime::parse(
                                r["updated_at"].as_str().unwrap_or(""),
                                false,
                            )
                            .is_some_and(|t| t.millis >= start)
                        });
                        values.sort_by(|a, b| {
                            b["updated_at"].as_str().cmp(&a["updated_at"].as_str())
                        });
                        s.sessions = values;
                        s.session_error = None;
                        s.load_page(cx);
                    }
                    Err(error) => {
                        s.sessions.clear();
                        s.session_rows.clear();
                        s.session_error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
fn calendar(days: u32) -> (Vec<String>, i64) {
    fn local<T: TryFrom<std::time::SystemTime>>(_: T) -> Option<T> {
        T::try_from(std::time::SystemTime::now()).ok()
    }
    let gpui_kit::base::Date::Single(Some(date)) =
        gpui_kit::base::Date::Single(Some("1970-01-01".parse().unwrap()))
    else {
        unreachable!()
    };
    let Some(now) = local(
        date.to_datetime("00:00:00".parse().unwrap())
            .in_tz("UTC")
            .unwrap(),
    ) else {
        return (vec![], 0);
    };
    let mut day = now.date();
    let mut dates = vec![day.to_string()];
    for _ in 1..days {
        if let Ok(previous) = day.yesterday() {
            day = previous;
            dates.push(day.to_string());
        }
    }
    let start = day
        .to_datetime("00:00:00".parse().unwrap())
        .to_zoned_datetime(now.time_zone().clone())
        .map(|z| z.timestamp().as_millisecond())
        .unwrap_or(0);
    dates.reverse();
    (dates, start)
}
fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(0.)
}
fn count(value: &Value) -> String {
    token_count(number(value))
}

fn token_count(value: f64) -> String {
    let (divisor, suffix) = if value >= 1_000_000. {
        (1_000_000., "M")
    } else if value >= 1_000. {
        (1_000., "K")
    } else {
        (1., "")
    };
    if suffix.is_empty() {
        return format!("{value:.0}");
    }
    format!(
        "{}{suffix}",
        format!("{:.1}", value / divisor)
            .trim_end_matches('0')
            .trim_end_matches('.')
    )
}
fn label(path: &[&str]) -> String {
    if let Some(value)=crate::native_language::label("UsageSettings",path){return value.to_owned();}
    static MESSAGES: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let mut value = MESSAGES.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/settings-usage-text.json"))
            .expect("usage messages")
    });
    for key in path {
        value = &value[*key];
    }
    value.as_str().unwrap_or_default().into()
}
fn requests(value: &Value) -> String {
    crate::session_usage::number(Some(value.as_u64().unwrap_or_else(|| number(value) as u64)))
}

fn points(value: &Value) -> String {
    let value = number(value);
    let rounded = format!("{value:.4}");
    let (whole, fraction) = rounded.split_once('.').unwrap_or((&rounded, ""));
    let Ok(integer) = whole.parse::<u64>() else { return rounded };
    let mut result = crate::session_usage::number(Some(integer));
    let fraction = fraction.trim_end_matches('0');
    if !fraction.is_empty() {
        result.push('.');
        result.push_str(fraction);
    }
    result
}
