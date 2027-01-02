use super::social_schedule::{fingerprint, Binding};
use crate::commands::plugin_apps::plugin_social_models;
use crate::db::AppDatabase;
use crate::models::AgentType;
use serde::Deserialize;
use serde_json::Value;

pub(super) const INVALID: &str = "采集范围或运行参数已变化，请检查任务并重新确认";
const MAX_TERMS: usize = 10;
const MAX_WORD: usize = 100;
const MAX_LINK: usize = 2048;
const MAX_TIMES: usize = 12;
const HOURS: u8 = 24;
const MINUTES: u8 = 60;
const MAX_READS: u64 = 200;
const MAX_AI: u64 = 100;
const MAX_FILTER: u64 = 99_999_999;
const COMMENT_OPTIONS: [u64; 6] = [0, 20, 50, 100, 200, 1200];
const POST_OPTIONS: [u64; 5] = [5, 10, 20, 30, 50];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Settings {
    pub task: String,
    pub title: String,
    pub mode: String,
    pub recipe: Value,
    pub model: String,
    #[serde(default, rename = "modelChannel")]
    pub model_channel: String,
    pub days: String,
    pub times: Vec<String>,
    pub every: u8,
    pub timezone: String,
    pub id: Option<i32>,
    pub revision: Option<String>,
}

pub(super) fn signature(value: &Value) -> String {
    let mut sorted = value.clone();
    sorted.sort_all_objects();
    fingerprint(&sorted.to_string())
}

fn cron(time: &str, dow: &str) -> Result<String, &'static str> {
    let (hour, minute) = time.split_once(':').ok_or(INVALID)?;
    let h = hour.parse::<u8>().map_err(|_| INVALID)?;
    let m = minute.parse::<u8>().map_err(|_| INVALID)?;
    if h >= HOURS || m >= MINUTES || time != format!("{h:02}:{m:02}") {
        return Err(INVALID);
    }
    Ok(format!("{m} {h} * * {dow}"))
}

fn valid_word(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.chars().count() <= max && !value.contains(char::is_control)
}

fn ai_required(recipe: &Value) -> bool {
    recipe["after"]["match"] == true || recipe["after"]["replies"] == true
}

impl Settings {
    pub fn schedules(&self) -> Result<Vec<String>, &'static str> {
        if self.days == "interval" && matches!(self.every, 1 | 2 | 3 | 4 | 6 | 8 | 12) {
            return Ok(vec![format!("0 */{} * * *", self.every)]);
        }
        let dow = match self.days.as_str() {
            "daily" => "*",
            "weekdays" => "1-5",
            "monday" => "1",
            _ => return Err(INVALID),
        };
        if self.times.is_empty() || self.times.len() > MAX_TIMES {
            return Err(INVALID);
        }
        if !self.times.windows(2).all(|pair| pair[0] < pair[1]) {
            return Err(INVALID);
        }
        self.times.iter().map(|time| cron(time, dow)).collect()
    }

    pub async fn verify(
        &self,
        db: &AppDatabase,
        context: (AgentType, &str),
    ) -> Result<(), &'static str> {
        if !valid_word(&self.task, MAX_WORD)
            || !valid_word(&self.title, MAX_WORD)
            || !matches!(self.mode.as_str(), "collect" | "remind" | "once")
        {
            return Err(INVALID);
        }
        let budget = Budget::new(&self.recipe)?;
        if budget.ai > 0 && self.mode != "remind" {
            plugin_social_models::require(db, context, (&self.model, &self.model_channel))
                .await
                .map_err(|_| "请刷新并重新选择当前账号可用的模型、渠道或路由组")?;
        } else if !self.model.is_empty() || !self.model_channel.is_empty() {
            return Err(INVALID);
        }
        Ok(())
    }

    pub fn description(&self) -> String {
        let when = if self.days == "interval" {
            format!("每 {} 小时", self.every)
        } else {
            self.times.join("、")
        };
        if self.mode == "remind" {
            return format!("{when} 到点提醒，在社媒线索中确认后再查询。");
        }
        let reads = &self.recipe["readCap"];
        let models = if self.model.is_empty() {
            "不调用模型".into()
        } else {
            format!("AI 最多分析 {} 次", self.recipe["aiCap"])
        };
        format!("{when} 自动采集，每次最多查询 {reads} 页，{models}。可能计费，不发送消息。")
    }
}

fn verify_recipe(recipe: &Value) -> Result<(), &'static str> {
    super::social_batch::parallelism(recipe)?;
    let platform = recipe["platform"].as_str().ok_or(INVALID)?;
    let action = recipe["action"].as_str().ok_or(INVALID)?;
    if !matches!(platform, "douyin" | "xiaohongshu" | "wechat" | "mp")
        || !matches!(action, "search" | "account" | "post" | "index")
        || (action == "index" && platform != "douyin")
    {
        return Err(INVALID);
    }
    let limit = recipe["limit"].as_u64().ok_or(INVALID)?;
    let count = recipe["comments"].as_u64().ok_or(INVALID)?;
    if !POST_OPTIONS.contains(&limit) || !COMMENT_OPTIONS.contains(&count) {
        return Err(INVALID);
    }
    verify_filters(recipe, count)
}

fn verify_filters(recipe: &Value, count: u64) -> Result<(), &'static str> {
    let after = &recipe["after"];
    let flags = ["match", "preferred", "replies", "dedup", "notify"];
    if !recipe["sub"].is_boolean() || !flags.iter().all(|key| after[*key].is_boolean()) {
        return Err(INVALID);
    }
    if count == 0 && (recipe["sub"] == true || after["replies"] == true) {
        return Err(INVALID);
    }
    verify_post_filters(recipe)
}

fn verify_post_filters(recipe: &Value) -> Result<(), &'static str> {
    if recipe["action"] == "index" && recipe["minComments"] != 0 {
        return Err("指数不提供评论总数，请把评论至少改为 0 后再运行");
    }
    let metrics = ["minLikes", "minComments"];
    if !metrics
        .iter()
        .all(|key| recipe[*key].as_u64().is_some_and(|n| n <= MAX_FILTER))
    {
        return Err(INVALID);
    }
    if !matches!(recipe["days"].as_u64(), Some(0 | 1 | 3 | 7 | 15 | 30)) {
        return Err(INVALID);
    }
    let excluded = recipe["exclude"].as_array().ok_or(INVALID)?;
    if excluded.len() > MAX_TERMS
        || !excluded
            .iter()
            .all(|v| v.as_str().is_some_and(|s| valid_word(s, MAX_WORD)))
    {
        return Err(INVALID);
    }
    Ok(())
}

fn permitted_target(recipe: &Value, input: &Value) -> bool {
    let contains = |v: &Value| {
        recipe["targets"]
            .as_array()
            .is_some_and(|list| list.contains(v))
    };
    let target = &input["target"];
    match input["action"].as_str() {
        Some("search" | "index") => input["action"] == recipe["action"] && contains(target),
        Some("resolve") => recipe["action"] == "account" && contains(target),
        Some("post") => recipe["action"] == "post" && contains(&input["requested"]),
        Some("account") => recipe["action"] == "account" && contains(&input["requested"]),
        Some("comments") => recipe["comments"].as_u64().is_some_and(|n| n > 0),
        Some("replies") => recipe["sub"] == true,
        _ => false,
    }
}

pub(super) struct Budget {
    reads: u64,
    ai: u64,
}

impl Budget {
    pub fn new(recipe: &Value) -> Result<Self, &'static str> {
        verify_recipe(recipe)?;
        let targets = recipe["targets"].as_array().ok_or(INVALID)?;
        let max = if recipe["action"] == "search" || recipe["action"] == "index" {
            MAX_WORD
        } else {
            MAX_LINK
        };
        if targets.is_empty()
            || targets.len() > MAX_TERMS
            || !targets
                .iter()
                .all(|v| v.as_str().is_some_and(|s| valid_word(s, max)))
        {
            return Err(INVALID);
        }
        let reads = recipe["readCap"]
            .as_u64()
            .filter(|n| (1..=MAX_READS).contains(n))
            .ok_or(INVALID)?;
        let ai = if ai_required(recipe) {
            recipe["aiCap"]
                .as_u64()
                .filter(|n| (1..=MAX_AI).contains(n))
                .ok_or(INVALID)?
        } else {
            0
        };
        Ok(Self { reads, ai })
    }

    pub fn allow_read(&mut self, recipe: &Value, input: &Value) -> Result<(), String> {
        if input["platform"] != recipe["platform"] || self.reads == 0 {
            return Err(INVALID.into());
        }
        if !permitted_target(recipe, input) {
            return Err(INVALID.into());
        }
        self.reads -= 1;
        Ok(())
    }

    pub fn allow_model(
        &mut self,
        (binding, recipe): (&Binding, &Value),
        input: &mut Value,
    ) -> Result<bool, String> {
        if self.ai == 0 || binding.model.is_empty() || input["channel"] != "reply" {
            return Err(INVALID.into());
        }
        if input["goal"] != recipe["goal"] || input["reference"] != recipe["reference"] {
            return Err(INVALID.into());
        }
        if input["comment"] == "" && recipe["after"]["match"] != true {
            return Err(INVALID.into());
        }
        if input["comment"] != "" && recipe["after"]["replies"] != true {
            return Err(INVALID.into());
        }
        let first = recipe["aiCap"] == self.ai;
        self.ai -= 1;
        input["model"] = Value::String(binding.model.clone());
        input["modelChannel"] = Value::String(binding.model_channel.clone());
        Ok(first)
    }
}
