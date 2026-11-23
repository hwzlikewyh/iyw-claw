use super::*;
impl Field {
    pub(super) fn row_values(&self, cx: &App) -> Vec<BTreeMap<&str, String>> {
        self.repeating
            .iter()
            .map(|r| {
                r.iter()
                    .map(|(id, f)| (id.as_str(), f.read(cx).value().to_string()))
                    .collect::<BTreeMap<_, _>>()
            })
            .filter(|r| r.values().any(|v| !v.trim().is_empty()))
            .collect()
    }
    pub(super) fn labels(&self, cx: &App) -> Vec<String> {
        if self.spec.control() == "repeat" {
            let rows = self.row_values(cx);
            return if rows.is_empty() && self.spec.optional {
                vec![]
            } else {
                vec![json!(rows).to_string()]
            };
        }
        let mut labels = self.chosen.clone();
        let value = self.value(cx);
        let value = if self.spec.secret || self.spec.input.is_some() {
            value.as_str()
        } else {
            value.trim()
        };
        let preserve = self.spec.input.as_ref().is_some_and(|s| {
            s.schema["type"] == "string"
                && (!self.spec.optional || s.default_values.iter().any(String::is_empty))
        });
        if !value.is_empty() || (labels.is_empty() && preserve) {
            labels.push(value.to_owned());
        }
        labels
    }
    pub(super) fn answered(&self, cx: &App) -> bool {
        if self.spec.control() == "repeat" {
            !self.row_values(cx).is_empty()
        } else {
            self.labels(cx).iter().any(|s| !s.is_empty())
        }
    }
    fn check(&self, cx: &App) -> Option<&'static str> {
        let labels = self.labels(cx);
        if labels.iter().any(|v| v.chars().count() > MAX_CHARS) {
            return Some("回答不能超过 4096 个字符。");
        }
        let schema = self.spec.input.as_ref().map(|s| &s.schema);
        let empty_allowed = schema.is_some_and(|v| {
            v["type"] == "string"
                && self.spec.options.is_empty()
                && v["minLength"].as_u64().unwrap_or(0) == 0
                || v["type"] == "array" && v["minItems"].as_u64().unwrap_or(0) == 0
        });
        if !self.answered(cx) {
            return (!self.spec.optional && !empty_allowed).then_some("请填写或选择此项。");
        }
        if self.spec.control() == "repeat" {
            let rows = self.row_values(cx);
            let ui = self.spec.ui.as_ref()?;
            if rows.len() > ui.max_rows.unwrap_or(MAX_ROWS) {
                return Some("条目数量超过允许范围。");
            }
            return rows
                .iter()
                .any(|r| {
                    ui.columns.iter().any(|col| {
                        col.required && r.get(col.id.as_str()).is_none_or(|s| s.trim().is_empty())
                    })
                })
                .then_some("请补全每个条目的必填项。");
        }
        let input = self.spec.input.as_ref()?;
        let s = &input.schema;
        let invalid = Some("输入不符合此字段的格式或范围要求。");
        if !input.allow_other
            && labels
                .iter()
                .any(|k| !self.spec.options.iter().any(|o| o.label == *k))
        {
            return invalid;
        }
        if s["type"] == "array" {
            return if within(labels.len() as f64, s, "minItems", "maxItems") {
                None
            } else {
                invalid
            };
        }
        if labels.len() != 1 {
            return invalid;
        }
        let value = input.values.get(&labels[0]).unwrap_or(&labels[0]);
        let good = match s["type"].as_str() {
            Some("number" | "integer") => value.trim().parse::<f64>().is_ok_and(|n| {
                n.is_finite()
                    && within(n, s, "minimum", "maximum")
                    && (s["type"] != "integer"
                        || n.fract() == 0. && n.abs() <= 9_007_199_254_740_991.)
            }),
            Some("boolean") => matches!(value.as_str(), "true" | "false"),
            _ => {
                within(value.chars().count() as f64, s, "minLength", "maxLength")
                    && match s["format"].as_str() {
                        Some("email") => value.split_once('@').is_some_and(|(u, d)| {
                            !u.is_empty()
                                && !d.is_empty()
                                && !d.contains('@')
                                && !value.chars().any(char::is_whitespace)
                        }),
                        Some("uri") => url::Url::parse(value).is_ok(),
                        Some("date") => valid_date(value),
                        _ => true,
                    }
            }
        };
        if good {
            None
        } else {
            invalid
        }
    }
}
fn valid_date(value: &str) -> bool {
    use gpui_kit::base::Date;
    if value.len() != 10 {
        return false;
    }
    let Ok(d) = value.parse() else { return false };
    Date::Single(Some(d)).to_string() == value
}
fn within(n: f64, s: &Value, low: &str, high: &str) -> bool {
    s[low].as_f64().is_none_or(|min| n >= min) && s[high].as_f64().is_none_or(|max| n <= max)
}
impl Question {
    pub(super) fn visible(&self, cx: &App) -> Vec<usize> {
        let mut shown: Vec<usize> = vec![];
        for (i, f) in self.fields.iter().enumerate() {
            if f.spec
                .ui
                .as_ref()
                .and_then(|u| u.when.as_ref())
                .is_none_or(|when| {
                    shown.iter().any(|j| {
                        let parent = &self.fields[*j];
                        parent.spec.id == when.question_id
                            && parent.labels(cx).contains(&when.equals)
                    })
                })
            {
                shown.push(i);
            }
        }
        shown
    }
    pub(super) fn check(&self, i: usize, shown: &[usize], cx: &App) -> Option<&'static str> {
        let f = &self.fields[i];
        if let Some(error) = f.check(cx) {
            return Some(error);
        }
        let id = f.spec.ui.as_ref()?.not_before.as_ref()?;
        let before = shown
            .iter()
            .map(|j| &self.fields[*j])
            .find(|p| p.spec.id == *id)?
            .value(cx);
        let value = f.value(cx);
        (!before.is_empty() && !value.is_empty() && value < before)
            .then_some("结束日期不能早于开始日期。")
    }
}
