use super::*;

impl Editor {
    fn validate_fields(&self, cx: &App) -> Result<(String, String, String), String> {
        let name = self.name.read(cx).value().trim().to_string();
        let prompt = self.prompt.read(cx).value().trim().to_string();
        let cron = self.cron.read(cx).value().trim().to_string();
        if name.is_empty() || prompt.is_empty() || cron.is_empty() {
            return Err("请填写名称、任务内容和运行计划".into());
        }
        if self.cadence != schedule::Schedule::Custom
            && self.cadence.cron(&self.time.read(cx).value()).is_none()
        {
            return Err("请输入有效时间，格式为 HH:mm".into());
        }
        if self.target.is_none() && self
            .folder
            .is_some_and(|id| !self.folders.iter().any(|f| super::id(f) == id))
        {
            return Err("目标文件夹不可用，请重新选择".into());
        }
        Ok((name, prompt, cron))
    }
    fn draft_config(&self, prompt: &str) -> Result<Value, String> {
        let mut config = if self.config.is_object() {
            self.config.clone()
        } else {
            json!({"config_values":{}})
        };
        if prompt != s(&self.original["config"], "display_text")
            || !config["prompt_blocks"].is_array()
        {
            config["prompt_blocks"] = json!([{"type":"text","text":prompt}]);
        }
        config["display_text"] = json!(prompt);
        config["notification_channel_id"] = json!(self.channel);
        for option in self.model_behavior() {
            config["config_values"][&option.id] = json!(option.current);
            if let Some(label) = option.options.iter().find(|v| v.id == option.current) {
                config["label_snapshot"]["config_labels"][&option.id] = json!(label.name);
            }
        }
        if let Some(target)=&self.target {
            return Ok(json!({"prompt_blocks":config["prompt_blocks"],"display_text":prompt,
                "notification_channel_id":self.channel,"bot_target":target,"config_values":{},"mode_id":null}));
        }
        if let Some(object)=config.as_object_mut(){object.remove("bot_target");}
        let model = s(&config["config_values"], "model");
        if (self.original["id"].is_null()
            || config["config_values"]["model"]
                != self.original["config"]["config_values"]["model"])
            && !self.models.iter().any(|m| m.id == model)
        {
            return Err("请从当前模型目录选择可用模型".into());
        }
        self.label_config(&mut config);
        Ok(config)
    }
    fn label_config(&self, config: &mut Value) {
        config["label_snapshot"]["agent_label"] =
            json!(crate::session_manager::builtin_name(&self.agent).unwrap_or("智能体"));
        config["label_snapshot"]["folder_label"] = json!(self
            .folders
            .iter()
            .find(|f| Some(id(f)) == self.folder)
            .map(|f| s(f, "name"))
            .unwrap_or("任务专属文件夹"));
        if let Some(model) = self
            .models
            .iter()
            .find(|m| m.id == s(&config["config_values"], "model"))
        {
            config["label_snapshot"]["config_labels"]["model"] = json!(model.name);
        }
        if let Some(def) = crate::selector_data::definitions().get(&self.agent) {
            for setting in &def.settings {
                if let Some(option) = setting
                    .options
                    .iter()
                    .find(|o| config["config_values"][&setting.id] == o.id)
                {
                    config["label_snapshot"]["config_labels"][&setting.id] = json!(option.name);
                }
            }
        }
    }
    pub(super) fn draft(&self, cx: &App) -> Result<Value, String> {
        let (name, prompt, cron) = self.validate_fields(cx)?;
        let config = self.draft_config(&prompt)?;
        let mut draft = self.original.clone();
        if !draft.is_object() {
            draft = json!({});
        }
        for (key, value) in [
            ("name", json!(name)),
            (
                "enabled",
                json!(self.original["enabled"].as_bool().unwrap_or(true)),
            ),
            ("trigger_kind", json!("schedule")),
            ("cron", json!(cron)),
            ("timezone", json!(self.timezone)),
            ("agent_type", json!(self.agent)),
            ("root_folder_id", json!(self.folder)),
            ("config", config),
        ] {
            draft[key] = value;
        }
        if self.target.is_some(){
            draft["agent_type"]=json!(self.bot_agent().ok_or("请重新选择可用的话题和 Bot")?);
            draft["root_folder_id"]=Value::Null;
        }
        if self.target.is_some() || draft["isolation"].is_null() {
            draft["isolation"] = json!("shared_in_root");
            draft["branch"] = Value::Null;
            draft["is_remote_branch"] = json!(false);
        }
        Ok(draft)
    }
}
