use gpui_kit::component::input::{InlineToken, InputContent};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const VARIABLE_PREFIX: &str = "scenario-variable:";
const SKILL_PREFIX: &str = "scenario-skill:";

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Variable {
    pub key: String,
    pub label: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub options: Vec<String>,
    pub default_value: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default = "enabled")]
    pub allow_custom: bool,
    #[serde(default, deserialize_with = "placeholder")]
    pub placeholder: String,
    #[serde(default)]
    pub custom: bool,
    #[serde(default)]
    pub instance: String,
}
fn placeholder<'de, D: serde::Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(input)?.unwrap_or_default())
}

fn enabled() -> bool {
    true
}

impl Variable {
    pub fn from_token(token: &InlineToken) -> Option<Self> {
        serde_json::from_str(token.id().strip_prefix(VARIABLE_PREFIX)?).ok()
    }
    pub fn value<'a>(&self, token: &'a InlineToken) -> &'a str {
        if token.text().as_ref() == format!("{{{{{}}}}}", self.key) {
            ""
        } else {
            token.text().as_ref()
        }
    }
    pub fn token(&self, value: &str) -> Result<InlineToken, String> {
        let id = serde_json::to_string(self).map_err(|e| e.to_string())?;
        let value = if value.is_empty() {
            format!("{{{{{}}}}}", self.key)
        } else {
            value.to_owned()
        };
        Ok(
            InlineToken::new(format!("{VARIABLE_PREFIX}{id}"), value)
                .with_label(self.label.clone()),
        )
    }
    fn initialize(&mut self) -> String {
        self.instance = uuid::Uuid::new_v4().to_string();
        let configured = self.default_value.as_deref().unwrap_or("").trim();
        self.custom = self.kind == "input"
            || (!configured.is_empty() && !self.options.iter().any(|o| o == configured));
        if self.kind == "select" && configured.is_empty() {
            self.options.first().cloned().unwrap_or_default()
        } else {
            configured.to_owned()
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Skill {
    pub id: String,
    pub slug: String,
    pub version: String,
    pub label: String,
    pub hidden: bool,
}
impl Skill {
    pub fn from_token(token: &InlineToken) -> Option<Self> {
        serde_json::from_str(token.id().strip_prefix(SKILL_PREFIX)?).ok()
    }
    pub fn from_scenario(item: &Value) -> Option<Self> {
        let id = item["skillPackageId"].as_str()?;
        let slug = item["skillPackageSlug"].as_str()?;
        if id == "0" || slug.is_empty() {
            return None;
        }
        Some(Self {
            id: id.into(),
            slug: slug.into(),
            version: item["skillPackageVersion"].as_str().unwrap_or("").into(),
            label: item["displayName"].as_str().unwrap_or(slug).into(),
            hidden: item["hideSkillReference"] == true,
        })
    }
    fn token(&self, agent: &str) -> Result<InlineToken, String> {
        let id = serde_json::to_string(self).map_err(|e| e.to_string())?;
        let prefix = if agent == "codex" { "$" } else { "/" };
        Ok(InlineToken::new(
            format!("{SKILL_PREFIX}{id}"),
            format!("{prefix}{}", self.slug),
        )
        .with_label(self.label.clone()))
    }
}

pub(crate) fn content(item: &Value, agent: &str) -> Result<InputContent, String> {
    let template = item["promptTemplate"].as_str().unwrap_or("");
    let variables = item["variables"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut builder = Builder::default();
    if let Some(skill) = Skill::from_scenario(item) {
        builder.token(skill.token(agent)?);
        builder.text.push(' ');
    }
    append_template(&mut builder, template, variables)?;
    let mut content = InputContent::new(builder.text);
    for (range, token) in builder.tokens {
        content = content
            .with_token(range, token)
            .map_err(|e| e.to_string())?;
    }
    Ok(content)
}

#[derive(Default)]
struct Builder {
    text: String,
    tokens: Vec<(std::ops::Range<usize>, InlineToken)>,
}
impl Builder {
    fn token(&mut self, token: InlineToken) {
        let start = self.text.len();
        self.text.push_str(token.text());
        self.tokens.push((start..self.text.len(), token));
    }
}
fn append_template(out: &mut Builder, template: &str, variables: &[Value]) -> Result<(), String> {
    let mut remaining = template;
    while let Some(start) = remaining.find("{{") {
        out.text.push_str(&remaining[..start]);
        let candidate = &remaining[start..];
        let Some(end) = candidate.find("}}") else {
            out.text.push_str(candidate);
            return Ok(());
        };
        let key = candidate[2..end].trim().to_ascii_lowercase();
        let valid = key.starts_with(|c: char| c.is_ascii_alphabetic())
            && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let spec = variables.iter().find(|v| {
            v["key"]
                .as_str()
                .is_some_and(|k| k.eq_ignore_ascii_case(&key))
        });
        if valid && (spec.is_some() || variables.is_empty()) {
            let mut variable = match spec {
                Some(v) => {
                    serde_json::from_value::<Variable>(v.clone()).map_err(|e| e.to_string())?
                }
                None => inferred(&key),
            };
            let value = variable.initialize();
            out.token(variable.token(&value)?);
        } else {
            out.text.push_str(&candidate[..end + 2]);
        }
        remaining = &candidate[end + 2..];
    }
    out.text.push_str(remaining);
    Ok(())
}
fn inferred(key: &str) -> Variable {
    let label = match key {
        "market" => "目标市场",
        "category" => "品类",
        "period" => "时间范围",
        "format" => "输出格式",
        "platform" => "平台",
        "files" => "文件",
        "materials" => "已有资料",
        _ => key,
    };
    Variable {
        key: key.into(),
        label: label.into(),
        kind: "input".into(),
        options: Vec::new(),
        default_value: None,
        required: false,
        allow_custom: true,
        placeholder: format!("填写{label}"),
        custom: true,
        instance: String::new(),
    }
}
