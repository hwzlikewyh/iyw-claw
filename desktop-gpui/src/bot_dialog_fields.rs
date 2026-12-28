use super::*;
use crate::selector_data::definitions;
impl Form {
    pub(super) fn bind_text_fields(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Invite {
            cx.subscribe(&self.name, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) { cx.notify(); }
            }).detach();
            return;
        }
        if !matches!(self.mode, Mode::Profile(_) | Mode::Group(_) | Mode::Topic(_)) {
            return;
        }
        for input in [&self.name, &self.detail] {
            cx.subscribe_in(input, w, |form, field, event: &InputEvent, w, cx| {
                match event {
                    InputEvent::PressEnter { secondary: false, shift: false }
                        if !field.read(cx).is_composing() => form.save(w, cx),
                    InputEvent::Change if form.field_error.as_ref().is_some_and(|(id, _)| *id == field.entity_id()) => {
                        form.field_error = None;
                        cx.notify();
                    }
                    _ => {}
                }
            }).detach();
        }
    }

    pub(super) fn load_models(&mut self, api: Option<Service>, cx: &mut Context<Self>) {
        let Some(api) = api else { return };
        self.model_request += 1;
        let request = self.model_request;
        self.model_error = false;
        let agent = self.agent.clone();
        cx.spawn(async move |form, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.agent_models(&agent)
                })
                .await;
            let _ = form.update(cx, |f, cx| {
                if f.model_request != request {
                    return;
                }
                match result {
                    Ok(models) => {
                        f.model_error = models.is_empty();
                        f.models = models;
                    }
                    Err(_) if matches!(f.mode, Mode::Profile(_)) => f.model_error = true,
                    Err(message) => f.error = Some(message),
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn option_fields(&self, cx: &Context<Self>) -> Div {
        let mut view = v_flex().gap_2().child("设置仅用于当前话题中的这位成员。");
        let Some(def) = definitions().get(&self.agent) else {
            return view.child("没有可用的智能体设置");
        };
        let mut modes = h_flex().flex_wrap().gap_1();
        for (i, item) in def.modes.iter().enumerate() {
            let id = item.id.clone();
            modes = modes.child(
                self.pick(("member-mode", i), (&item.name, self.options.mode.as_ref() == Some(&id)), cx)
                    .on_click(cx.listener(move |f, _, _, cx| {
                        f.options.mode = Some(id.clone());
                        cx.notify();
                    })),
            );
        }
        view = view.child(modes).child("模型");
        let current = self.options.values.get("model");
        let mut models = h_flex().flex_wrap().gap_1();
        for (i, model) in self.models.iter().enumerate() {
            let id = model.id.clone();
            models = models.child(
                self.pick(("member-model", i), (&model.name, current == Some(&id)), cx).on_click(
                    cx.listener(move |f, _, _, cx| {
                        f.options.values.insert("model".into(), id.clone());
                        let options = f.models[i].behavior(def, &f.options);
                        for setting in options {
                            f.options.values.insert(setting.id, setting.current);
                        }
                        cx.notify();
                    }),
                ),
            );
        }
        view = view.child(models);
        if let Some(model) = self.models.iter().find(|m| current == Some(&m.id)) {
            for setting in model.behavior(def, &self.options) {
                let mut row = h_flex().flex_wrap().gap_1().child(setting.label);
                for (i, item) in setting.options.into_iter().enumerate() {
                    let key = setting.id.clone();
                    let id = item.id;
                    row = row.child(
                        self.pick(("bot-parameter", i), (&item.name, setting.current == id), cx).on_click(
                            cx.listener(move |f, _, _, cx| {
                                f.options.values.insert(key.clone(), id.clone());
                                cx.notify();
                            }),
                        ),
                    );
                }
                view = view.child(div().id(SharedString::from(setting.id)).child(row));
            }
        }
        view
    }
}
