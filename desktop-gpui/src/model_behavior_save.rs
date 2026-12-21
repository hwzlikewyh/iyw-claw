use super::*;

impl Workspace {
    pub(crate) fn set_model_behavior(
        &mut self,
        model: String,
        option: (String, String),
        cx: &mut Context<Self>,
    ) {
        if self.controls.saving.is_some() || self.pending || self.busy {
            return;
        }
        let scope = self.selector_scope();
        let mut selected = self
            .controls
            .model_choice(&scope, &model, self.selector_selection());
        let (key, value) = option;
        let changed = self.selector_selection().values.get("model") != Some(&model);
        selected.values.insert(key.clone(), value.clone());
        selected.dirty = true;
        self.controls.error = None;
        let Some(connection) = self.connection.clone() else {
            self.controls.save(&scope, selected, &key);
            cx.notify();
            return;
        };
        let epoch = self.controls.epoch;
        self.controls.saving = Some(scope.clone());
        self.run(
            cx,
            {
                let agent = scope.0.clone();
                let (conn, model, key, value) = (
                    connection.clone(),
                    model.clone(),
                    key.clone(),
                    value.clone(),
                );
                move |api| {
                    if changed {
                        api.set_selector((&conn, &agent), ("model", &model))?;
                    }
                    Ok(api.set_selector((&conn, &agent), (&key, &value)))
                }
            },
            move |s, result, cx| {
                if s.controls.epoch != epoch {
                    return;
                }
                s.controls.saving = None;
                if s.connection.as_deref() != Some(&connection) || s.selector_scope() != scope {
                    return;
                }
                if result.as_ref().map_or_else(|e| Some(e), |r| r.as_ref().err())
                    .is_some_and(|e| crate::request_error::connection_error(e).is_some()) {
                    s.recover_setting(connection, (selected, key, value), cx);
                    return;
                }
                let result = match result {
                    Ok(applied) => applied,
                    Err(error) => {
                        s.controls.error = Some(crate::request_error::setting_error(&error));
                        return;
                    }
                };
                {
                    selected.dirty = false;
                    if let Ok(snapshot) = &result {
                        if snapshot["config_options"].is_array() {
                            s.controls
                                .live_options
                                .insert(scope.clone(), snapshot["config_options"].clone());
                        }
                        s.controls
                            .awaiting
                            .insert(scope.clone(), (key.clone(), value));
                        s.controls.save(&scope, selected, &key);
                    } else if changed {
                        let previous =
                            s.controls
                                .model_choice(&scope, &model, s.selector_selection());
                        s.controls
                            .awaiting
                            .insert(scope.clone(), ("model".into(), model));
                        s.controls.save(&scope, previous, "model");
                    }
                }
                if let Err(error) = result {
                    s.controls.error = Some(crate::request_error::setting_error(&error));
                }
            },
        );
        cx.notify();
    }
}
