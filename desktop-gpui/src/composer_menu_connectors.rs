use super::*;

pub(super) fn switch_track(checked: bool, cx: &App) -> Div {
    let colors = cx.theme();
    h_flex()
        .w(rems(2.25)).h(rems(1.25)).px(rems(0.125))
        .flex_shrink_0().items_center().rounded_full()
        .bg(if checked { colors.primary } else { colors.muted_foreground.opacity(0.3) })
        .when(checked, |track| track.justify_end())
        .child(div().size(rems(1.)).rounded_full().bg(colors.background).shadow_sm())
}

pub(super) fn rows(data: &Value) -> Vec<Item> {
    let selected = data["selected"].as_array();
    data["connectors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let id = v["id"].as_str()?;
            let mut row = Item::new(v["name"].as_str()?, Action::Connector(id.into()));
            let checked = selected.is_some_and(|a| a.iter().any(|k| k == id));
            row.checked = Some(checked);
            row.disabled = !checked && v["compatible"] != true;
            row.icon = Some(IconName::Plug);
            row.detail = [v["protocol"].as_str(), v["reason"].as_str()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            Some(row)
        })
        .collect()
}
impl Menu {
    pub(super) fn connector_note(&self, cx: &Context<Self>) -> Div {
        v_flex()
            .px_3()
            .py_1()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child("选择会自动记住")
            .when(self.scope.conversation.is_none(), |s| {
                s.child("可以在发送首条消息前选择连接器；选择后为本对话保存。")
            })
    }
    pub(super) fn connector_footer(&self, cx: &Context<Self>) -> Div {
        let busy = self.saving;
        let mut panel = v_flex().border_t_1().border_color(cx.theme().border).pt_1();
        if let Some(id) = &self.confirmation {
            let id = id.clone();
            return panel
                .child(div().px_3().py_2().text_sm().child("所选连接器需要迁移旧配置。继续迁移并应用选择？"))
                .child(
                    h_flex()
                        .child(Button::new("cancel-migration").child("取消").on_click(cx.listener(
                            |s, _, _, cx| {
                                s.confirmation = None;
                                cx.notify();
                            },
                        )))
                        .child(Button::new("confirm-migration").child("确认迁移").on_click(cx.listener(
                            move |s, _, w, cx| {
                                s.confirmation = None;
                                s.save_connector(&id, w, cx);
                            },
                        ))),
                );
        }
        if let Some(e) = &self.connectors.error {
            if self.connectors.rows.is_some() {
                panel =
                    panel.child(div().px_3().text_xs().text_color(cx.theme().danger).child(e.clone())).child(
                        Button::new("refresh-connectors")
                            .child("重新加载")
                            .on_click(cx.listener(|s, _, _, cx| s.load(Section::Connector, cx))),
                    );
            }
        }
        if self.connector_data["reconnect_required"] == true
            && self.owner.upgrade().is_some_and(|s| s.read(cx).connection.is_some())
        {
            let mut item = Item::new("重新连接以应用", Action::ApplyConnectors);
            item.disabled =
                busy || self.owner.upgrade().is_none_or(|s| s.read(cx).streaming || s.read(cx).busy);
            panel = panel.child(self.item_view((usize::MAX - 1, &item), cx));
        }
        let mut manage = Item::new("管理连接器", Action::Market);
        manage.icon = Some(IconName::Settings);
        panel.child(self.item_view((usize::MAX, &manage), cx))
    }
    fn selection(&self, id: &str) -> Vec<String> {
        let mut selected: Vec<_> = self.connector_data["selected"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        if selected.iter().any(|v| v == id) {
            selected.retain(|v| v != id);
        } else {
            selected.push(id.into());
        }
        selected
    }
    pub(super) fn toggle_connector(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        if self.connectors.loading || self.saving {
            return;
        }
        let selected = self.selection(&id);
        if self.connector_data["connectors"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| v["requires_migration"] == true && selected.iter().any(|id| v["id"] == id.as_str()))
        {
            self.confirmation = Some(id);
            cx.notify();
            return;
        }
        self.save_connector(&id, w, cx);
    }
    fn save_connector(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(api), Some(owner)) = (self.api.clone(), self.owner.upgrade()) else {
            return;
        };
        let work = owner.read(cx);
        if Scope::of(work) != self.scope || self.saving {
            return;
        }
        let project = work.project.clone().filter(|_| self.scope.path.is_some());
        let session = work.selected.clone();
        let scope = self.scope.clone();
        let selected = self.selection(id);
        let revision = self.connector_data["revision"].clone();
        self.saving = true;
        cx.spawn_in(w, async move |view, cx| {
            let original = scope.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let (folder, chat) =
                        api.prepare_conversation((project, None), session, scope.agent.clone())?;
                    let saved = api.call::<Value>(
                        "mcp_conversation_set",
                        json!({"input":{"conversationId":chat.id,"revision":revision,"selected":selected}}),
                    );
                    Ok::<_, String>((folder, chat, saved))
                })
                .await;
            // 新对话可能已创建但配置保存失败，绑定已创建的对话以供重试。
            let mut status = Ok(Value::Null);
            let _ = owner.update(cx, |s, cx| {
                if Scope::of(s) != original {
                    return;
                }
                match result {
                    Ok((p, chat, saved)) => {
                        if original.conversation.is_none() {
                            s.bind_tab(&p, &chat);
                            s.project = Some(p);
                            s.selected = Some(chat);
                            s.refresh_sidebar(cx);
                        }
                        if let Err(e) = &saved {
                            s.status = e.clone();
                        }
                        status = saved;
                    }
                    Err(e) => {
                        s.status = e.clone();
                        status = Err(e);
                    }
                }
                cx.notify();
            });
            let _ = view.update(cx, |s, cx| {
                s.saving = false;
                match status {
                    Ok(data) if data.is_object() => {
                        s.connector_data = data;
                        s.load(Section::Connector, cx);
                    }
                    Err(e) => s.connectors.error = Some(e),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn reconnect(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(owner), Some(api)) = (self.owner.upgrade(), self.api.clone()) else {
            return;
        };
        let s = owner.read(cx);
        let (Some(old), Some(project), Some(chat)) =
            (s.connection.clone(), s.project.clone(), s.selected.clone())
        else {
            return;
        };
        if s.busy || s.pending || s.streaming || Scope::of(s) != self.scope {
            return;
        }
        let selection = s.selector_selection();
        let scope = self.scope.clone();
        self.saving = true;
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let r: Value =
                        api.call("acp_disconnect_for_replacement_detailed", json!({"connectionId":old}))?;
                    if r["replaced"] != true && r["reason"] != "already_absent" {
                        return Err("当前会话尚不能重新连接".into());
                    }
                    api.connect((&project, &chat, false), &selection).map(|conn| (chat.id, conn))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.saving = false;
                match result {
                    Ok((id, conn)) => {
                        let _ = owner.update(cx, |s, cx| {
                            if Scope::of(s) == scope {
                                s.connection = Some(conn.clone());
                                s.observe(id, conn, cx);
                            }
                        });
                        s.load(Section::Connector, cx);
                    }
                    Err(e) => s.connectors.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
