use super::*;
impl Setup {
    pub(super) fn authenticate(&mut self, scan: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let values = self.values(cx);
        let kind = self.kind.clone();
        let region = self.region;
        if !scan {
            let required = if self.value("token", cx).is_empty() && !self.has_token {
                Some("secretRequired")
            } else if kind == "lark"
                && (self.value("app_id", cx).is_empty() || self.value("chat_id", cx).is_empty())
            {
                Some("market.larkFieldsRequired")
            } else if kind == "wecom_ai_bot" && self.value("bot_id", cx).is_empty() {
                Some("botIdRequired")
            } else if kind == "dingtalk" && self.value("client_id", cx).is_empty() {
                Some("clientIdRequired")
            } else {
                None
            };
            if let Some(key) = required {
                self.error = Some(label(&key.split('.').collect::<Vec<_>>()));
                cx.notify();
                return;
            }
        }
        self.busy = true;
        self.error = None;
        let (api, mut working) = (self.host.api.clone(), self.working.clone());
        cx.spawn_in(w,async move|view,cx|{
            let (working,result)=cx.background_executor().spawn(async move{
                let result=(||{
                    working=Some(auth_draft(&api,(&kind,region),working.clone(),&values,scan)?);
                    let row=working.as_ref().unwrap();
                    if !scan{
                        let token=values["token"].as_str().unwrap_or_default();
                        if !token.is_empty(){let _:Value=api.call("save_chat_channel_token",json!({"channelId":row["id"],"token":token,"configPatchJson":null}))?;}
                        let _:Value=api.call("test_chat_channel",json!({"id":row["id"]}))?;
                    }Ok::<_,String>(())
                })();(working,result)
            }).await;
            let _=view.update_in(cx,|s,w,cx|{s.busy=false;s.working=working;match result{Ok(())=>{
                if scan{if let Some(channel)=&s.working{qr::Qr::open((s.host.clone(),channel.clone(),(s.kind=="lark").then_some(s.region),Some(cx.weak_entity())),w,cx);}}
                else{s.authenticated(cx);}
            },Err(error)=>s.error=Some(error)}cx.notify();});
        }).detach();
        cx.notify();
    }
    pub(super) fn save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(working) = self.working.clone() else {
            return;
        };
        let values = self.values(cx);
        let kind = self.kind.clone();
        let edit = self.mode == Mode::Edit;
        if kind == "wecom_agent" && self.daily && self.value("user_id", cx).is_empty() {
            self.error = Some(label(&["market", "wecomAgent", "reportUserRequired"]));
            cx.notify();
            return;
        }
        let required = if self.value("name", cx).is_empty() {
            Some("nameRequired")
        } else if edit && kind == "lark" && self.value("chat_id", cx).is_empty() {
            Some("chatIdRequired")
        } else if edit && kind == "wecom_ai_bot" && self.value("bot_id", cx).is_empty() {
            Some("botIdRequired")
        } else if edit && kind == "dingtalk" && self.value("client_id", cx).is_empty() {
            Some("clientIdRequired")
        } else if edit
            && kind == "wecom_ai_bot"
            && self.daily
            && self.value("chat_id", cx).is_empty()
        {
            Some("chatIdRequired")
        } else {
            None
        };
        if let Some(key) = required {
            self.error = Some(label(&[key]));
            cx.notify();
            return;
        }
        let daily = self.daily && (edit || kind != "dingtalk");
        let mut patch = json!({"defaultAgentType":self.agent});
        if edit {
            patch_edit(&mut patch, &kind, &values);
            if kind == "wecom_ai_bot"
                && self.group
                    != config(&working)["group_auto_reply_enabled"]
                        .as_bool()
                        .unwrap_or(true)
            {
                patch["groupAutoReplyEnabled"] = self.group.into();
            }
        } else {
            patch["setupState"] = "ready".into();
        }
        if kind == "wecom_agent" {
            patch["defaultUserId"] = if self.value("user_id", cx).is_empty() {
                Value::Null
            } else {
                values["user_id"].clone()
            };
        }
        let request = json!({"id":working["id"],"name":values["name"],"enabled":if edit{Value::Null}else{json!(true)},"configPatchJson":patch.to_string(),"dailyReportEnabled":daily,"dailyReportTime":if daily{values["time"].clone()}else{Value::Null}});
        self.busy = true;
        self.error = None;
        let api = self.host.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let mut updated = api.call::<Value>("update_chat_channel", request)?;
                    let token = values["token"].as_str().unwrap_or_default();
                    if edit && !token.is_empty() {
                        let _: Value = api.call(
                            "save_chat_channel_token",
                            json!({"channelId":working["id"],"token":token,"configPatchJson":null}),
                        )?;
                        updated = api
                            .call::<Vec<Value>>("list_chat_channels", json!({}))?
                            .into_iter()
                            .find(|row| row["id"] == working["id"])
                            .unwrap_or(updated);
                    }
                    Ok::<_, String>(updated)
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(updated) => {
                        s.working = Some(updated.clone());
                        let _ = s.host.root.update(cx, |root, cx| root.load(false, cx));
                        if updated["runtime_status"] == "error" {
                            s.error = Some(format!(
                                "{}：{}",
                                label(&["savedButConnectFailed"]),
                                text_value(&updated, "last_error")
                            ));
                        } else {
                            w.close_dialog(cx);
                            let _ = s
                                .host
                                .root
                                .update(cx, |root, cx| root.select("connected", None, w, cx));
                        }
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
fn patch_edit(patch: &mut Value, kind: &str, values: &Value) {
    match kind {
        "lark" => {
            patch["appId"] = values["app_id"].clone();
            patch["chatId"] = values["chat_id"].clone();
        }
        "wecom_ai_bot" => {
            patch["botId"] = values["bot_id"].clone();
            patch["defaultChatid"] = values["chat_id"].clone();
            patch["defaultChatType"] = 1.into();
        }
        "dingtalk" => patch["clientId"] = values["client_id"].clone(),
        _ => {}
    }
}
fn auth_draft(
    api: &Service,
    (kind, region): (&str, &str),
    working: Option<Value>,
    values: &Value,
    scan: bool,
) -> Result<Value, String> {
    if let Some(row) = working {
        if scan && kind != "lark" {
            return Ok(row);
        }
        let mut patch = if scan {
            json!({"larkRegion":region})
        } else {
            json!({"setupState":"pending_auth"})
        };
        if !scan {
            match kind {
                "lark" => {
                    patch["appId"] = values["app_id"].clone();
                    patch["chatId"] = values["chat_id"].clone();
                    patch["larkRegion"] = region.into();
                }
                "wecom_ai_bot" => {
                    patch["botId"] = values["bot_id"].clone();
                    patch["defaultChatid"] = values["chat_id"].clone();
                }
                _ => patch["clientId"] = values["client_id"].clone(),
            }
        }
        return api.call(
            "update_chat_channel",
            json!({"id":row["id"],"configPatchJson":patch.to_string()}),
        );
    }
    let mut cfg = json!({"setup_state":"pending_auth"});
    match kind {
        "lark" => {
            cfg["app_id"] = values["app_id"].clone();
            cfg["chat_id"] = values["chat_id"].clone();
            cfg["lark_region"] = region.into();
        }
        "wecom_ai_bot" => {
            cfg["bot_id"] = values["bot_id"].clone();
            cfg["default_chatid"] = values["chat_id"].clone();
        }
        _ => cfg["client_id"] = values["client_id"].clone(),
    }
    api.call("create_chat_channel",json!({"name":label(&["market","draftNames",kind]),"channelType":kind,"configJson":cfg.to_string(),"enabled":false,"dailyReportEnabled":false}))
}
