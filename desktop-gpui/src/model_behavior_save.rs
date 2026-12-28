use super::*;

impl Workspace {
    pub(crate) fn set_model_behavior(
        &mut self,
        model: String,
        option: (String, String),
        cx: &mut Context<Self>,
    ) {
        if self.controls.saving.is_some() || self.pending || self.busy || self.delivery.dispatching(self.tab_id()) {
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
        self.controls.failed_model = None;
        let Some(connection) = self.connection.clone() else {
            self.controls.save(&scope, selected, &key);
            cx.notify();
            return;
        };
        let epoch = self.controls.epoch;
        let workspace_epoch = self.epoch;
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
                    let confirmed = changed.then(|| api.set_selector((&conn, &agent), ("model", &model))).transpose()?;
                    let applied = api.set_selector((&conn, &agent), (&key, &value));
                    Ok(applied.map_err(|error| (error, confirmed)))
                }
            },
            move |s, result, cx| {
                if s.controls.epoch != epoch || s.epoch != workspace_epoch {
                    return;
                }
                s.controls.saving = None;
                s.controls.requested_model = None;
                let queued = s.controls.queued_model.take();
                if s.selector_scope() != scope { return; }
                if s.connection.as_deref() != Some(&connection) {
                    if let Some(next) = queued { s.set_selector("model".into(), next, cx); }
                    return;
                }
                let error = match &result {
                    Err(error) | Ok(Err((error, _))) => Some(error),
                    Ok(Ok(_)) => None,
                };
                if error.is_some_and(|e| crate::request_error::connection_error(e).is_some()) {
                    s.controls.queued_model = queued;
                    s.recover_setting(connection, (selected, key, value), cx);
                    return;
                }
                let result = match result {
                    Ok(applied) => applied,
                    Err(error) => {
                        if changed { s.controls.failed_model = Some(model); }
                        s.controls.error = Some(crate::request_error::setting_error(&error));
                        if let Some(next) = queued { s.set_selector("model".into(), next, cx); }
                        return;
                    }
                };
                match result {
                    Ok(snapshot) => s.controls.save_runtime((&scope, selected), (key, value), snapshot),
                    Err((error, confirmed)) => {
                        if let Some(snapshot) = confirmed {
                            let previous = s.controls.model_choice(&scope, &model, s.selector_selection());
                            s.controls.save_runtime((&scope, previous), ("model".into(), model), snapshot);
                        }
                        s.controls.error = Some(crate::request_error::setting_error(&error));
                    }
                }
                if let Some(next) = queued { s.set_selector("model".into(), next, cx); }
            },
        );
        cx.notify();
    }
}
