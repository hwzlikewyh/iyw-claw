//! 模型可用性与默认模型设置。
//!
//! 「停用」必须全局生效：设置页、会话内选择器（前端 `buildAgentOptionsSnapshot`
//! 与 Rust 本地模型网关的 `project`/`selectable`）以及内置生图/视频工具读的
//! 是同一份状态，所以设置存在数据库的 `app_metadata` 表而不是 localStorage。
//!
//! 存储结构（键 [`STORAGE_KEY]`）：
//! `{"disabled":{"chat":[],"image":[],"video":[]},
//!   "auto":{"chat":false,"image":false,"video":false},
//!   "defaults":{"chat":null,"image":null,"video":null}}`
//!
//! - `disabled` 是用户逐个停用的模型 ID。
//! - `auto` 为该类别开启「自动选择」：开启时由平台决定启用哪些模型，`disabled`
//!   不生效（但不丢弃，关掉自动选择后恢复）。
//! - `defaults` 为指定默认模型；`null` 表示「自动选择」。
use std::sync::{OnceLock, RwLock};

use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};

use crate::db::error::DbError;
use crate::db::service::app_metadata_service;

pub const STORAGE_KEY: &str = "model_availability.v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelKind {
    Chat,
    Image,
    Video,
}

impl ModelKind {
    pub const ALL: [ModelKind; 3] = [ModelKind::Chat, ModelKind::Image, ModelKind::Video];
}

/// 按模型类别分栏的同一类取值。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelKindMap<T> {
    pub chat: T,
    pub image: T,
    pub video: T,
}

impl<T> Default for ModelKindMap<T>
where
    T: Default,
{
    fn default() -> Self {
        Self {
            chat: T::default(),
            image: T::default(),
            video: T::default(),
        }
    }
}

impl<T> ModelKindMap<T> {
    pub fn get(&self, kind: ModelKind) -> &T {
        match kind {
            ModelKind::Chat => &self.chat,
            ModelKind::Image => &self.image,
            ModelKind::Video => &self.video,
        }
    }

    pub fn get_mut(&mut self, kind: ModelKind) -> &mut T {
        match kind {
            ModelKind::Chat => &mut self.chat,
            ModelKind::Image => &mut self.image,
            ModelKind::Video => &mut self.video,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelAvailability {
    /// 每个类别里被用户停用的模型 ID。
    pub disabled: ModelKindMap<Vec<String>>,
    /// 每个类别是否开启「自动选择」。
    pub auto: ModelKindMap<bool>,
    /// 每个类别指定的默认模型；`None` 表示「自动选择」。
    pub defaults: ModelKindMap<Option<String>>,
}

fn normalize_id(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

impl ModelAvailability {
    /// 去掉空白 ID、去重并排序，保证同一份设置字符串表示稳定。
    pub fn normalized(mut self) -> Self {
        for kind in ModelKind::ALL {
            let list = self.disabled.get_mut(kind);
            let mut ids: Vec<String> = list.iter().filter_map(|id| normalize_id(id)).collect();
            ids.sort();
            ids.dedup();
            *list = ids;
            let default = self.defaults.get_mut(kind);
            *default = default.as_deref().and_then(normalize_id);
        }
        self
    }

    /// 该类别是否由「自动选择」接管启用开关。
    pub fn auto_enabled(&self, kind: ModelKind) -> bool {
        *self.auto.get(kind)
    }

    /// 某个模型是否被用户停用；开启自动选择时不生效。
    pub fn is_disabled(&self, kind: ModelKind, model: &str) -> bool {
        if self.auto_enabled(kind) {
            return false;
        }
        let target = model.trim();
        if target.is_empty() {
            return false;
        }
        self.disabled
            .get(kind)
            .iter()
            .any(|id| id.eq_ignore_ascii_case(target))
    }

    /// 该类别是否有需要执行的停用。开启自动选择或一个都没停用时为 `false`：
    /// 调用方据此判断能不能走「不读模型目录」的原路径。
    pub fn has_disabled(&self, kind: ModelKind) -> bool {
        !self.auto_enabled(kind) && !self.disabled.get(kind).is_empty()
    }

    /// 实际生效的默认模型：指定了但已被停用的默认值等同于「自动选择」。
    pub fn effective_default(&self, kind: ModelKind) -> Option<String> {
        let id = self.defaults.get(kind).as_deref()?;
        (!self.is_disabled(kind, id)).then(|| id.to_string())
    }

    /// 设置页保存：类别级「自动选择」开关。
    pub fn set_auto(&mut self, kind: ModelKind, enabled: bool) {
        *self.auto.get_mut(kind) = enabled;
    }

    /// 设置页保存：单个模型的启用开关。只在非自动选择时生效——
    /// 自动选择期间不动停用列表，否则关掉自动选择后原来的停用记录就丢了。
    pub fn set_model_enabled(&mut self, kind: ModelKind, model: &str, enabled: bool) {
        if self.auto_enabled(kind) {
            return;
        }
        let Some(id) = normalize_id(model) else {
            return;
        };
        let list = self.disabled.get_mut(kind);
        list.retain(|item| !item.eq_ignore_ascii_case(&id));
        if !enabled {
            list.push(id);
        }
    }

    /// 设置页保存：指定或清除默认模型。
    pub fn set_default(&mut self, kind: ModelKind, model: Option<String>) {
        *self.defaults.get_mut(kind) = model.as_deref().and_then(normalize_id);
    }
}

fn cache() -> &'static RwLock<ModelAvailability> {
    static CACHE: OnceLock<RwLock<ModelAvailability>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(ModelAvailability::default()))
}

/// 当前进程缓存的一份设置。未加载成功时按「全部启用、默认自动选择」处理。
pub fn current() -> ModelAvailability {
    cache()
        .read()
        .map(|value| value.clone())
        .unwrap_or_default()
}

fn update_cache(value: &ModelAvailability) {
    if let Ok(mut cached) = cache().write() {
        *cached = value.clone();
    }
}

pub async fn load(conn: &DatabaseConnection) -> Result<ModelAvailability, DbError> {
    let raw = app_metadata_service::get_value(conn, STORAGE_KEY).await?;
    let value = raw
        .as_deref()
        .and_then(|text| serde_json::from_str::<ModelAvailability>(text).ok())
        .unwrap_or_default()
        .normalized();
    update_cache(&value);
    Ok(value)
}

pub async fn save(
    conn: &DatabaseConnection,
    value: ModelAvailability,
) -> Result<ModelAvailability, DbError> {
    let value = value.normalized();
    let encoded = serde_json::to_string(&value).map_err(|error| {
        DbError::Validation(format!("model availability could not be encoded: {error}"))
    })?;
    app_metadata_service::upsert_value(conn, STORAGE_KEY, &encoded).await?;
    update_cache(&value);
    Ok(value)
}

/// 启动时把已保存的设置装进缓存；失败只记日志，按默认值继续运行。
pub async fn initialize(conn: &DatabaseConnection) {
    if let Err(error) = load(conn).await {
        tracing::warn!(%error, "[ModelAvailability] failed to load saved availability");
    }
}

/// 对话模型是否被用户停用（全局口径，供本地模型网关过滤选择器与校验新选择）。
pub fn chat_model_disabled(model: &str) -> bool {
    current().is_disabled(ModelKind::Chat, model)
}

/// 模型目录条目（带 `id` 字段）是否被用户停用。
/// 内置生图/视频工具的模型列表与选路共用这一个口径，避免各处各写一遍。
pub fn entry_disabled(kind: ModelKind, entry: &serde_json::Value) -> bool {
    entry
        .get("id")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|id| current().is_disabled(kind, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_keeps_everything_enabled_and_auto_default() {
        let value = ModelAvailability::default();
        assert!(!value.is_disabled(ModelKind::Chat, "gpt-5"));
        assert_eq!(value.effective_default(ModelKind::Video), None);
    }

    #[test]
    fn auto_disables_the_disabled_list_but_keeps_it() {
        let mut value = ModelAvailability::default();
        value.set_model_enabled(ModelKind::Chat, "gpt-5", false);
        assert!(value.is_disabled(ModelKind::Chat, " GPT-5 "));
        value.set_auto(ModelKind::Chat, true);
        assert!(!value.is_disabled(ModelKind::Chat, "gpt-5"));
        value.set_auto(ModelKind::Chat, false);
        assert!(value.is_disabled(ModelKind::Chat, "gpt-5"));
    }

    #[test]
    fn disabled_default_falls_back_to_auto() {
        let mut value = ModelAvailability::default();
        value.set_default(ModelKind::Image, Some("gpt-image-2".into()));
        assert_eq!(
            value.effective_default(ModelKind::Image).as_deref(),
            Some("gpt-image-2")
        );
        value.set_model_enabled(ModelKind::Image, "gpt-image-2", false);
        assert_eq!(value.effective_default(ModelKind::Image), None);
    }

    #[test]
    fn has_disabled_only_reports_an_enforced_list() {
        let mut value = ModelAvailability::default();
        assert!(!value.has_disabled(ModelKind::Image));
        value.set_model_enabled(ModelKind::Image, "gpt-image-2", false);
        assert!(value.has_disabled(ModelKind::Image));
        assert!(!value.has_disabled(ModelKind::Video));
        // 开启自动选择后停用列表不生效，不能因此去读模型目录。
        value.set_auto(ModelKind::Image, true);
        assert!(!value.has_disabled(ModelKind::Image));
    }

    #[test]
    fn round_trips_camel_free_json_shape() {
        let mut value = ModelAvailability::default();
        value.set_default(ModelKind::Chat, Some("  model-a  ".into()));
        value.set_model_enabled(ModelKind::Video, "muse-video", false);
        let raw = serde_json::to_string(&value.normalized()).unwrap();
        assert_eq!(
            raw,
            r#"{"disabled":{"chat":[],"image":[],"video":["muse-video"]},"auto":{"chat":false,"image":false,"video":false},"defaults":{"chat":"model-a","image":null,"video":null}}"#
        );
        let parsed: ModelAvailability = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed, value.normalized());
    }

    #[test]
    fn unknown_or_partial_json_falls_back_to_defaults() {
        let parsed: ModelAvailability =
            serde_json::from_str(r#"{"disabled":{"chat":["x"]}}"#).unwrap();
        assert!(parsed.is_disabled(ModelKind::Chat, "x"));
        assert_eq!(parsed.effective_default(ModelKind::Chat), None);
        let partial: ModelAvailability = serde_json::from_str("{}").unwrap();
        assert_eq!(partial, ModelAvailability::default());
    }
}
