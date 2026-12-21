use crate::service::Service;
use gpui_kit::{App, Context, Global};
use serde_json::Value;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    OnceLock,
};

#[derive(Clone, Copy)]
pub(crate) struct LanguageChanged;
impl Global for LanguageChanged {}
static ENGLISH: AtomicBool = AtomicBool::new(false);
static REVISION: AtomicU64 = AtomicU64::new(0);

pub(crate) fn load<T: 'static>(api: Service, cx: &mut Context<T>) {
    let revision = REVISION.load(Ordering::Relaxed);
    let query = api.read_async::<Value>(
        cx.background_executor(),
        "get_system_language_settings",
        serde_json::json!({}),
    );
    cx.spawn(async move |_, cx| {
        if let Ok(settings) = query.await {
            let _ = cx.update(|cx| {
                if REVISION.load(Ordering::Relaxed) == revision {
                    apply(&settings, cx);
                }
            });
        }
    })
    .detach();
}

pub(crate) fn apply(settings: &Value, cx: &mut App) {
    let english = if settings["mode"] == "manual" {
        settings["language"] == "en"
    } else {
        system_english()
    };
    REVISION.fetch_add(1, Ordering::Relaxed);
    if ENGLISH.swap(english, Ordering::Relaxed) != english {
        cx.set_global(LanguageChanged);
        cx.refresh_windows();
        #[cfg(windows)]
        crate::tray::refresh(cx);
    }
}
pub(crate) fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}
pub(crate) fn catalog() -> &'static Value {
    static CATALOG: OnceLock<Value> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../../src/i18n/messages/en.json"))
            .expect("English messages")
    })
}
pub(crate) fn active_catalog() -> &'static Value {
    static CHINESE: OnceLock<Value> = OnceLock::new();
    if english() { return catalog(); }
    CHINESE.get_or_init(|| {
        serde_json::from_str(include_str!("../../src/i18n/messages/zh-CN.json"))
            .expect("Chinese messages")
    })
}

pub(crate) fn label(scope: &str, path: &[&str]) -> Option<&'static str> {
    if !english() {
        return None;
    }
    let mut value = catalog();
    if !scope.is_empty() {
        value = value.get(scope)?;
    }
    for key in path {
        value = value.get(*key)?;
    }
    value.as_str()
}
fn system_english() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserPreferredUILanguages(
                flags: u32,
                count: *mut u32,
                names: *mut u16,
                size: *mut u32,
            ) -> i32;
        }
        const MUI_LANGUAGE_NAME: u32 = 8;
        let (mut count, mut size) = (0, 0);
        unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                std::ptr::null_mut(),
                &mut size,
            )
        };
        if size > 0 && size <= 65536 {
            let mut names = vec![0u16; size as usize];
            if unsafe {
                GetUserPreferredUILanguages(
                    MUI_LANGUAGE_NAME,
                    &mut count,
                    names.as_mut_ptr(),
                    &mut size,
                )
            } != 0
            {
                for entry in names.split(|ch| *ch == 0) {
                    if let Some(en) = language(&String::from_utf16_lossy(entry)) {
                        return en;
                    }
                }
            }
        }
    }
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|key| std::env::var(key).ok())
        .find_map(|value| value.split(':').find_map(language))
        .unwrap_or(true)
}
fn language(name: &str) -> Option<bool> {
    let name = name.trim().to_ascii_lowercase();
    if name.starts_with("zh") {
        Some(false)
    } else if name.starts_with("en") {
        Some(true)
    } else {
        None
    }
}

/// 处理内置中英文资源中的单层数量格式，保留普通占位符与复数前后的文案。
pub(crate) fn count_label(message: &str, count: usize) -> String {
    let number = count.to_string();
    let Some((prefix, forms)) = message.split_once("{count, plural,") else {
        return message.replace("{count}", &number);
    };
    let Some((forms, suffix)) = forms.split_once("}}") else {
        return message.replace("{count}", &number);
    };
    let select = |key: &str| {
        let (_, value) = forms.split_once(key)?;
        Some(value.split('}').next().unwrap_or_default())
    };
    let branch = if count == 1 { select("one {") } else { None };
    let value = branch.or_else(|| select("other {")).unwrap_or("#");
    format!("{prefix}{}{suffix}", value.replace('#', &number))
}
