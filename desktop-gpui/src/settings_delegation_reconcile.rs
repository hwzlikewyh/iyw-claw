use super::*;
const MODEL_FIELDS:[&str;9]=["model","context_window","compaction_threshold","reasoning_effort","effort","thought_level","fast-mode","fast","fast_mode"];
impl General {
    pub(super) fn reconcile_defaults(&mut self,cx:&mut Context<Self>){
        let Some(catalog)=self.controls.catalogs.get(&self.selected_agent).filter(|c|!c.loading && c.error.is_none())else{return;};
        let mut selection=self.default_selection();
        if !MODEL_FIELDS.iter().any(|key|selection.values.contains_key(*key)){return;}
        if selection.values.get("model").is_some_and(|id|!catalog.models.iter().any(|m|m.id==*id)){return;}
        let before=selection.values.clone();let settings=self.default_settings();
        for key in MODEL_FIELDS{
            if let Some(setting)=settings.iter().find(|s|s.id==key){
                if !selection.values.get(key).is_some_and(|id|setting.options.iter().any(|o|o.id==*id)){
                    selection.values.insert(key.into(),setting.current.clone());
                }
            }else{selection.values.remove(key);}
        }
        if selection.values!=before{
            self.delegation["agent_defaults"][&self.selected_agent]=json!({"mode_id":selection.mode,"config_values":selection.values});cx.notify();
        }
    }
}
