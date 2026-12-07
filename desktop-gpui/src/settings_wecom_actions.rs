use super::*;
impl Wizard {
    pub(super) fn save(&mut self, regenerate: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(url) = self.url(cx) else {
            self.error = Some(label(&["market", "wecomAgent", "parametersRequired"]));
            cx.notify();
            return;
        };
        let (corp, agent, secret) = (
            self.value("corp", cx),
            self.value("agent", cx),
            self.value("secret", cx),
        );
        if corp.is_empty()
            || agent.is_empty()
            || !agent.bytes().all(|b| b.is_ascii_digit())
            || secret.is_empty()
            || self.secrets.token.is_empty()
        {
            self.error = Some(label(&["market", "wecomAgent", "parametersRequired"]));
            cx.notify();
            return;
        }
        self.busy = true;
        self.error = None;
        let (api, secrets, working) = (
            self.host.api.clone(),
            self.secrets.clone(),
            self.working.clone(),
        );
        cx.spawn_in(w,async move|view,cx|{
            let (row,result)=cx.background_executor().spawn(async move{
                let mut row=working;let result=(||{
                    let fresh=row.is_none();
                    if fresh{row=Some(api.call::<Value>("create_chat_channel",json!({"name":label(&["market","draftNames","wecom_agent"]),"channelType":"wecom_agent",
                        "configJson":json!({"corp_id":corp,"agent_id":agent,"callback_path":secrets.path,"external_base_url":url,"setup_state":"pending_callback"}).to_string(),"enabled":false,"dailyReportEnabled":false}))?);}
                    let current=row.as_ref().unwrap();
                    let patch=if fresh{None}else if regenerate{Some(json!({"callbackPath":secrets.path,"setupState":"pending_callback"}).to_string())}
                        else{Some(json!({"corpId":corp,"agentId":agent,"callbackPath":secrets.path,"externalBaseUrl":url,"setupState":"pending_callback"}).to_string())};
                    let saved=api.call::<Value>("save_chat_channel_token",json!({"channelId":current["id"],"token":json!({"version":1,"app_secret":secret,"callback_token":secrets.token,"encoding_aes_key":secrets.aes}).to_string(),"configPatchJson":patch}));
                    if let Err(error)=saved{if fresh{let _:Result<Value,_>=api.call("delete_chat_channel",json!({"id":current["id"]}));row=None;}return Err(error);}
                    let id=row.as_ref().unwrap()["id"].clone();
                    row=api.call::<Vec<Value>>("list_chat_channels",json!({}))?.into_iter().find(|v|v["id"]==id);
                    if row.is_none(){return Err("渠道保存后无法找到，请刷新重试".into());}
                    if !regenerate{let _:Value=api.call("test_chat_channel",json!({"id":id}))?;}
                    Ok::<_,String>(())
                })();(row,result)
            }).await;
            let _=view.update_in(cx,|s,w,cx|{s.busy=false;s.working=row;match result{Ok(())=>{s.step=3;s.secrets_available=true;s.verified=false;s.poll=None;s.sync_step(w,cx);},Err(error)=>s.error=Some(error)}cx.notify();});
        }).detach();
        cx.notify();
    }
    pub(super) fn regenerate(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        w.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            let owner = owner.clone();
            dialog
                .title(label(&["market", "wecomAgent", "regenerateTitle"]))
                .child(form::status(
                    &label(&["market", "wecomAgent", "regenerateDescription"]),
                    false,
                    cx,
                ))
                .child(
                    h_flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("cancel-wecom-regenerate")
                                .outline()
                                .h_9()
                                .px_3()
                                .rounded(px(26.))
                                .label(label(&["cancel"]))
                                .on_click(|_, w, cx| w.close_dialog(cx)),
                        )
                        .child(
                            Button::new("confirm-wecom-regenerate")
                                .primary()
                                .h_9()
                                .px_3()
                                .rounded(px(26.))
                                .label(label(&["market", "wecomAgent", "regenerateAction"]))
                                .on_click(move |_, w, cx| {
                                    w.close_dialog(cx);
                                    let _ = owner.update(cx, |s, cx| {
                                        if s.busy {
                                            return;
                                        }
                                        match secrets::generate() {
                                            Ok(next) => {
                                                s.secrets = next;
                                                s.verified = false;
                                                s.poll = None;
                                                s.secrets_available = true;
                                                if s.value("secret", cx).is_empty() {
                                                    s.step = 2;
                                                } else {
                                                    s.save(true, w, cx);
                                                }
                                            }
                                            Err(error) => s.error = Some(error),
                                        }
                                        cx.notify();
                                    });
                                }),
                        ),
                )
        });
    }
}
