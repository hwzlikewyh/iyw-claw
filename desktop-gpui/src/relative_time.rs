use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn relative_time(iso: &str) -> String {
    let Some(instant) = MessageTime::parse(iso, false) else {
        return String::new();
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let minutes = (now - instant.millis.div_euclid(1000)).max(0) / 60;
    match minutes {
        0 => "now".into(),
        1..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        1440..43200 => format!("{}d", minutes / 1440),
        43200..518400 => format!("{}mo", minutes / 43200),
        _ => format!("{}y", minutes / 518400),
    }
}
pub(crate) struct MessageTime {
    pub millis: i64,
    pub local_clock: String,
}

impl MessageTime {
    pub fn parse(iso: &str, local_clock: bool) -> Option<Self> {
        let (millis, local_clock) = timestamp(iso, local_clock.then_some("%H:%M"))?;
        Some(Self {
            millis,
            local_clock,
        })
    }
}

pub(crate) fn local_date_text(iso: &str, pattern: &str) -> Option<String> {
    timestamp(iso, Some(pattern)).map(|(_, text)| text)
}

fn timestamp(iso: &str, pattern: Option<&str>) -> Option<(i64, String)> {
    let (date, time) = iso.split_once('T')?;
    let gpui_kit::base::Date::Single(Some(day)) =
        gpui_kit::base::Date::Single(Some(date.parse().ok()?))
    else {
        return None;
    };
    let zone = time.find(['Z', '+', '-'])?;
    let offset = &time[zone..];
    let clock = time[..zone].parse().ok()?;
    let zoned = day.to_datetime(clock).in_tz("UTC").ok()?;
    let offset = offset_seconds(offset)?;
    let delta = std::time::Duration::from_secs(offset.unsigned_abs());
    let adjusted = if offset < 0 {
        zoned.checked_add(delta)
    } else {
        zoned.checked_sub(delta)
    }
    .ok()?;
    let millis = adjusted.timestamp().as_millisecond();
    let text = match pattern {
        Some(pattern) => in_system_zone(adjusted)?.strftime(pattern).to_string(),
        None => String::new(),
    };
    Some((millis, text))
}

// GPUI 日历使用 Jiff。SystemTime 往返转换会应用系统时区和该时刻的夏令时规则。
fn in_system_zone<T>(time: T) -> Option<T>
where
    SystemTime: TryFrom<T>,
    T: TryFrom<SystemTime>,
{
    T::try_from(SystemTime::try_from(time).ok()?).ok()
}

pub(crate) fn local_midnight() -> Option<i64> {
    let gpui_kit::base::Date::Single(Some(day)) =
        gpui_kit::base::Date::Single(Some("1970-01-01".parse().ok()?))
    else { return None };
    let origin = day.to_datetime("00:00:00".parse().ok()?).in_tz("UTC").ok()?;
    fn now<T: TryFrom<SystemTime>>(_: T) -> Option<T> {
        T::try_from(SystemTime::now()).ok()
    }
    Some(now(origin)?.start_of_day().ok()?.timestamp().as_millisecond())
}

fn offset_seconds(offset: &str) -> Option<i64> {
    if offset == "Z" {
        return Some(0);
    }
    let (h, m) = offset.get(1..)?.split_once(':')?;
    let h = h.parse::<u8>().ok()?;
    let m = m.parse::<u8>().ok()?;
    if h > 23 || m > 59 {
        return None;
    }
    let seconds = i64::from(h) * 3600 + i64::from(m) * 60;
    Some(if offset.starts_with('-') {
        -seconds
    } else {
        seconds
    })
}
