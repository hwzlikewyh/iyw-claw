use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Deserialize)]
pub(crate) struct OptionItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}
#[derive(Clone, Deserialize)]
pub(crate) struct Setting {
    pub id: String,
    pub label: String,
    pub current: String,
    pub options: Vec<OptionItem>,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Definition {
    pub modes: Vec<OptionItem>,
    pub default_mode: Option<String>,
    pub settings: Vec<Setting>,
    pub effort_config_id: Option<String>,
    pub fast_config_id: Option<String>,
}
pub(crate) fn definitions() -> &'static HashMap<String, Definition> {
    static DATA: std::sync::OnceLock<HashMap<String, Definition>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/agent-controls.json"))
            .expect("Agent control definitions")
    })
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Selection {
    pub mode: Option<String>,
    pub values: BTreeMap<String, String>,
    #[serde(default)]
    pub dirty: bool,
    #[serde(skip)]
    pub connect_response_style: String,
}

impl Selection {
    pub(crate) fn read_options(&mut self, options: &Value) {
        for item in options.as_array().into_iter().flatten() {
            if let (Some(id), Some(value)) = (item["id"].as_str(), item["kind"]["current_value"].as_str()) {
                self.values.insert(id.into(), value.into());
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct Model {
    pub id: String,
    pub name: String,
    pub description: String,
    pub display_group: Option<String>,
    pub icon: Option<String>,
    pub multiplier: Option<f64>,
    pub efforts: Vec<String>,
    pub default_effort: Option<String>,
    pub fast: bool,
    pub fast_default: bool,
    pub limits: Value,
}
impl Model {
    pub fn parse(payload: &Value) -> Result<Vec<Self>, String> {
        let rows = payload["data"]
            .as_array()
            .ok_or("模型目录没有返回数据列表")?;
        let mut seen = std::collections::HashSet::new();
        let models: Vec<_> = rows
            .iter()
            .filter_map(|raw| {
                let id = raw["id"].as_str()?.trim();
                if id.is_empty() || !seen.insert(id.to_owned()) {
                    return None;
                }
                Some(Self {
                    id: id.into(),
                    name: raw["display_name"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(id)
                        .trim()
                        .into(),
                    description: raw["description"].as_str().unwrap_or("").trim().into(),
                    display_group: raw["display_group"].as_str().map(|s| s.trim().to_owned()),
                    icon: raw["icon_url"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
                        .map(str::to_owned),
                    multiplier: raw["price_multiplier"]
                        .as_f64()
                        .filter(|v| v.is_finite() && *v >= 0.),
                    efforts: strings(&raw["reasoning"]["efforts"]),
                    default_effort: raw["reasoning"]["default_effort"]
                        .as_str()
                        .map(str::to_owned),
                    fast: raw["fast_mode"]["supported"] == true,
                    fast_default: raw["fast_mode"]["default_enabled"] == true,
                    limits: raw["limits"].clone(),
                })
            })
            .collect();
        if models.is_empty() && !rows.is_empty() {
            return Err("模型目录没有有效的模型".into());
        }
        Ok(models)
    }
    pub fn behavior(&self, definition: &Definition, choice: &Selection) -> Vec<Setting> {
        let mut result = Vec::new();
        if let Some(id) = &definition.effort_config_id {
            if !self.efforts.is_empty() {
                let initial = self
                    .default_effort
                    .as_ref()
                    .filter(|v| self.efforts.contains(v))
                    .unwrap_or(&self.efforts[0]);
                result.push(setting(
                    id,
                    "思考强度",
                    initial,
                    &self.efforts,
                    choice,
                    effort_label,
                ));
            }
        }
        if let Some(id) = &definition.fast_config_id {
            if self.fast {
                result.push(setting(
                    id,
                    "响应速度",
                    if self.fast_default { "on" } else { "off" },
                    &["off".into(), "on".into()],
                    choice,
                    |v| {
                        if v == "on" {
                            "快速".into()
                        } else {
                            "标准".into()
                        }
                    },
                ));
            }
        }
        result.extend(crate::selector_limits::settings(&self.limits, choice));
        result
    }
}
fn strings(raw: &Value) -> Vec<String> {
    let mut result = Vec::new();
    for text in raw
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !result.iter().any(|s| s == text) {
            result.push(text.to_owned());
        }
    }
    result
}
pub(super) fn setting(
    id: &str,
    label: &str,
    initial: &str,
    values: &[String],
    choice: &Selection,
    display: impl Fn(&str) -> String,
) -> Setting {
    let current = choice
        .values
        .get(id)
        .filter(|v| values.contains(v))
        .map(String::as_str)
        .unwrap_or(initial);
    Setting {
        id: id.into(),
        label: label.into(),
        current: current.into(),
        options: values
            .iter()
            .map(|v| OptionItem {
                id: v.clone(),
                name: display(v),
                description: None,
            })
            .collect(),
    }
}
fn effort_label(value: &str) -> String {
    match value {
        "none" | "off" => "不思考",
        "minimal" => "最低",
        "low" => "低",
        "medium" => "中",
        "high" => "高",
        "xhigh" | "extra-high" => "极高",
        "max" => "最高",
        _ => value,
    }
    .into()
}
