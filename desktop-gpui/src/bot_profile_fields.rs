use crate::choice_menu::ChoiceMenu;
use super::*;
impl Form {
    // 没有历史 Bot 时，不能靠已保存的头像判断后台是否支持新字段。
    pub(super) fn check_new_bot_features(&self, api: Option<Service>, cx: &mut Context<Self>) {
        let Some(api) = api else { return };
        let status = api.read_async::<Value>(cx.background_executor(), "health", json!({}));
        cx.spawn(async move |form, cx| {
            let Ok(data) = status.await else { return };
            let Some(version) = data["version"].as_str().and_then(|v| semver::Version::parse(v).ok()) else {
                return;
            };
            let supported = semver::Version::new(0, 1, 437);
            if version < supported { return; }
            let _ = form.update(cx, |f, cx| {
                if f.saving || f.extended { return; }
                f.extended = true;
                if matches!(f.mode, Mode::Profile(_)) && !f.agent.is_empty() {
                    f.load_models(Some(api), cx);
                }
                cx.notify();
            });
        }).detach();
    }
    pub(super) fn avatars(&self, cx: &Context<Self>) -> Div {
        let mut choices = h_flex().flex_wrap().gap_1();
        let c = crate::appearance::Colors::get(cx);
        for (index, face) in avatar::FACES.iter().copied().enumerate() {
            choices = choices.child(
                gpui_kit::base::Button::new(("bot-face", index))
                    .accessibility_label(face)
                    .selected(index == self.avatar)
                    .rounded_full()
                    .size_8()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(index == self.avatar, |v| {
                        v.shadow(vec![BoxShadow::new(px(0.), px(0.), c.primary).spread_radius(px(2.))])
                    })
                    .hover(move |v| v.bg(c.muted))
                    .disabled(self.saving)
                    .child(avatar::badge(Some(index), true, cx))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.avatar = index;
                        cx.notify();
                    })),
            );
        }
        v_flex().gap_2().child("头像").child(choices)
    }
    pub(super) fn agent_tabs(&self, s: &Workspace, cx: &Context<Self>) -> AnyElement {
        let c = crate::appearance::Colors::get(cx);
        let mut tabs = h_flex().h_8().rounded_lg().p_0p5().bg(c.muted);
        let mut agents: Vec<_> = s.agents.iter().filter(|a| a.enabled).collect();
        agents.sort_by_key(|a| a.agent_type != "codex");
        for (i, a) in agents.into_iter().enumerate() {
            let key = a.agent_type.clone();
            tabs = tabs.child(
                gpui_kit::base::Button::new(("bot-agent", i))
                    .accessibility_label(a.name.clone())
                    .h_7()
                    .px_3()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .rounded_md()
                    .text_size(px(13.))
                    .selected(key == self.agent)
                    .text_color(c.muted_fg)
                    .when(key == self.agent, |b| b.bg(c.background).text_color(c.foreground))
                    .disabled(!a.available || self.saving)
                    .child(a.name.clone())
                    .on_click(cx.listener(move |f, _, _, cx| {
                        if f.agent == key {
                            return;
                        }
                        f.agent = key.clone();
                        f.model_id.clear();
                        f.models.clear();
                        if f.extended {
                            f.reload_models(cx);
                        }
                        cx.notify();
                    })),
            );
        }
        h_flex().id("bot-agents").min_w_0().overflow_x_scroll().child(tabs).into_any_element()
    }
    fn reload_models(&mut self, cx: &mut Context<Self>) {
        let api = self.owner.upgrade().and_then(|s| s.read(cx).api.clone());
        self.load_models(api, cx);
        cx.notify();
    }
    pub(super) fn default_model(&self, cx: &Context<Self>) -> Div {
        let current = self.model_id.clone();
        let mut choices = vec![(String::new(), "跟随智能体设置".to_owned())];
        choices.extend(self.models.iter().map(|m| (m.id.clone(), m.name.clone())));
        if !choices.iter().any(|(id, _)| id == &current) {
            choices.push((current.clone(), current.clone()));
        }
        let label = choices.iter().find(|(id, _)| id == &current).map(|(_, n)| n.clone()).unwrap_or_default();
        let owner = cx.weak_entity();
        let picker = Button::new("bot-model")
            .outline()
            .h_9()
            .w_full()
            .justify_between()
            .disabled(self.saving)
            .accessibility_label(format!("默认模型 {label}"))
            .label(label)
            .dropdown_caret(true)
            .choices("默认模型", move |menu| {
                for (id, name) in &choices {
                    let owner = owner.clone();
                    let key = id.clone();
                    menu.option(name.clone(), id == &current, move |_, cx| {
                        let _ = owner.update(cx, |f, cx| {
                            f.model_id = key.clone();
                            cx.notify();
                        });
                    });
                }
            });
        v_flex().gap_2().child("默认模型").child(picker).when(self.model_error, |row| {
            row.child(
                Button::new("retry-default-model")
                    .ghost()
                    .small()
                    .label("重新加载模型")
                    .on_click(cx.listener(|f, _, _, cx| f.reload_models(cx))),
            )
        })
    }
    pub(super) fn pick_workspace(&mut self, cx: &mut Context<Self>) {
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("添加工作区".into()),
        });
        cx.spawn(async move |form, cx| {
            let result = picker.await;
            let _ = form.update(cx, |f, cx| {
                if f.saving {
                    return;
                }
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            f.picked = Some(path.to_string_lossy().into_owned());
                            f.folder = None;
                            f.error = None;
                        }
                    }
                    Ok(Err(error)) => f.error = Some(error.to_string()),
                    _ => return,
                }
                cx.notify();
            });
        })
        .detach();
    }
}
