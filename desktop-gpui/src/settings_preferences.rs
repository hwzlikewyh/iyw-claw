use gpui_kit::{App, Global};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub(crate) const DEFAULT_TAB_LIMIT: usize = 8;
#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub tab_limit: usize,
    pub task_notifications: bool,
    pub office_auto_preview: bool,
    pub shortcuts: std::collections::BTreeMap<String, String>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            tab_limit: DEFAULT_TAB_LIMIT,
            task_notifications: true,
            office_auto_preview: true,
            shortcuts: Default::default(),
        }
    }
}
impl Global for Preferences {}

impl Preferences {
    fn path() -> Result<PathBuf, String> {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("iyw-claw-gpui-workspace/settings.json"))
            .ok_or_else(|| "无法定位本机设置目录".into())
    }
    pub(crate) fn load(cx: &mut App) {
        let value = Self::path()
            .ok()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        cx.set_global::<Self>(value);
    }
    pub(crate) fn current(cx: &App) -> Self {
        cx.try_global::<Self>().cloned().unwrap_or_default()
    }
    pub(crate) fn save(&self, cx: &mut App) -> Result<(), String> {
        let path = Self::path()?;
        let data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let temp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&temp, data)?;
            std::fs::rename(&temp, &path)
        })();
        if let Err(error) = result {
            let _ = std::fs::remove_file(&temp);
            return Err(format!("无法保存设置：{error}"));
        }
        cx.set_global(self.clone());
        cx.refresh_windows();
        Ok(())
    }
    pub(crate) fn web_script(&self) -> String {
        let values = serde_json::json!({
            "iyw-claw:conversation-tab-limit":self.tab_limit.to_string(),
            "iyw-claw-task-completion-notification":self.task_notifications.to_string()
            ,"workspace:office-auto-preview":self.office_auto_preview.to_string()
            ,"settings:shortcuts:v1":serde_json::to_string(&self.shortcuts).unwrap_or_default()
        });
        format!(
            "for(const [key,value] of Object.entries({values})){{const oldValue=localStorage.getItem(key);if(oldValue===value)continue;localStorage.setItem(key,value);window.dispatchEvent(new StorageEvent('storage',{{key,oldValue,newValue:value}}));}}"
        )
    }
}

impl crate::workspace::Workspace {
    pub(crate) fn observe_app_preferences(cx: &mut gpui_kit::Context<Self>) {
        cx.observe_global::<Preferences>(|s, cx| {
            s.sync_task_notifications(cx);
            let script = Preferences::current(cx).web_script();
            if let Some(web) = s.page_view.as_ref().and_then(|(_, page)| page.web()) {
                let _ = web.read(cx).raw().evaluate_script(&script);
            }
            if let Some(surface) = &s.auxiliary {
                surface.read(cx).sync_app_preferences(&script, cx);
            }
            if let Some(settings) = &s.settings_window {
                settings.sync_preferences(script, cx);
            }
        })
        .detach();
    }
}
