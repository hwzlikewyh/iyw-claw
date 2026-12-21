use crate::choice_menu::ChoiceMenu;
use super::*;
use gpui_kit::component::{
    notification::Notification,
};
pub(in super::super) struct Deletion {
    api: Service,
    owner: WeakEntity<Memory>,
    entry: Option<Value>,
    scope: &'static str,
    purge: bool,
    confirmed: bool,
    revision: Value,
    cloud_version: Value,
    loading: bool,
    busy: bool,
    error: Option<String>,
}
impl Deletion {
    pub(in super::super) fn open(
        api: Service,
        owner: WeakEntity<Memory>,
        entry: Option<Value>,
        w: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| {
            let revision = entry
                .as_ref()
                .map(|entry| entry["expectedRevision"].clone())
                .unwrap_or(Value::Null);
            let mut s = Self {
                api,
                owner,
                entry,
                scope: "memory",
                purge: false,
                confirmed: false,
                revision, cloud_version:Value::Null,
                loading: false,
                busy: false,
                error: None,
            };
            if s.entry.is_none() {
                s.load(cx);
            }
            s
        });
        w.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            let state = view.read(cx);
            dialog
                .title(if state.entry.is_some() {
                    label(&["entries", "forgetTitle"])
                } else {
                    label(&["clear", "title"])
                })
                .w(px(448.))
                .close_button(!state.busy)
                .overlay_closable(!state.busy)
                .keyboard(!state.busy)
                .child(view.clone())
        });
    }
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.loading = true;
        self.error = None;
        self.confirmed = false;
        self.revision = Value::Null;
        self.cloud_version = self.owner.upgrade().map(|s|s.read(cx).account.status["version"].clone()).unwrap_or_default();
        let api = self.api.clone();
        cx.spawn(async move|view,cx|{
            let result=cx.background_executor().spawn(async move{api.call::<Value>("list_user_memory_entries",json!({"request":{"document":"memory","query":"","offset":0,"includeInactive":true}}))}).await;
            let _=view.update(cx,|s,cx|{s.loading=false;match result{Ok(value)=>s.revision=value["revision"].clone(),Err(error)=>s.error=Some(error)}cx.notify();});
        }).detach();
        cx.notify();
    }
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy
            || self.loading
            || self.revision.is_null()
            || (self.entry.is_none() && !self.confirmed)
        {
            return;
        }
        let forget = self.entry.is_some();
        let mut request = if let Some(entry) = &self.entry {
            json!({"id":entry["id"],"document":entry["document"],"expectedRevision":self.revision,"purgeBackups":self.purge,"confirmation":"FORGET"})
        } else {
            json!({"scope":self.scope,"expectedRevision":self.revision,"purgeBackups":self.purge,"confirmation":"CLEAR"})
        };
        if !forget && self.cloud_version.as_str().is_some_and(|v|!v.is_empty()) {request["cloudVersion"]=self.cloud_version.clone();}
        let command = if forget {
            "forget_user_memory"
        } else {
            "clear_user_memory"
        };
        self.busy = true;
        self.error = None;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, json!({"request":request})) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(value) => {
                        if forget && value["forgotten"] != true {
                            s.error = Some(label(&["entries", "forgetFailed"]));
                            cx.notify();
                            return;
                        }
                        let residual = value["residualBackupPaths"].as_array().map_or(0, Vec::len)
                            + value["residualFilePaths"].as_array().map_or(0, Vec::len);
                        let caption = if forget {
                            label(&["entries", "forgotten"])
                        } else {
                            label(&["clear", "cleared"])
                        };
                        let mut detail = if forget {
                            label(&[
                                "entries",
                                if residual > 0 {
                                    "backupResidual"
                                } else {
                                    "noBackupResidual"
                                },
                            ])
                        } else {
                            label(&["clear", if residual > 0 { "residual" } else { "complete" }])
                        }
                        .replace("{count}", &residual.to_string());
                        if let Some(n)=value["cloudPending"].as_u64().filter(|n|*n>0){detail.push_str(&format!(" 另有 {n} 项云端变更待同步。"));}
                        w.close_dialog(cx);
                        w.push_notification(
                            Notification::success(format!("{caption}\n{detail}")),
                            cx,
                        );
                        changed(&s.owner, cx);
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn scope_choice(&self, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let selected = self.scope;
        let choice = form::select("memory-clear-scope", label(&["clear", self.scope]), cx)
            .w_full()
            .rounded(px(8.))
            .disabled(self.busy)
            .choices(label(&["clear", "scope"]), move |menu| {
                for scope in ["memory", "all"] {
                    let owner = owner.clone();
                    menu.option(label(&["clear", scope]), scope == selected, move |_, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            s.scope = scope;
                            s.confirmed = false;
                            cx.notify();
                        });
                    });
                }
            });
        v_flex()
            .gap_2()
            .child(div().text_sm().child(label(&["clear", "scope"])))
            .child(choice)
            .child(form::status(
                &label(&[
                    "clear",
                    if self.scope == "memory" {
                        "memoryDescription"
                    } else {
                        "allDescription"
                    },
                ]),
                false,
                cx,
            ))
    }
}
impl Render for Deletion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let forget = self.entry.is_some();
        let namespace = if forget { "entries" } else { "clear" };
        let mut body = v_flex().gap_4().child(form::status(
            &label(&[
                namespace,
                if forget {
                    "forgetDescription"
                } else {
                    "description"
                },
            ]),
            false,
            cx,
        ));
        if !forget {
            body = body.child(self.scope_choice(cx));
        }
        body = body.child(
            Checkbox::new("memory-purge-backups")
                .label(label(&[namespace, "purgeBackups"]))
                .checked(self.purge)
                .disabled(self.busy)
                .on_click(cx.listener(|s, value: &bool, _, cx| {
                    s.purge = *value;
                    cx.notify();
                })),
        );
        if !forget {
            body = body.when(self.cloud_version.as_str().is_some_and(|v|!v.is_empty()),|v|v.child("同时清除当前账号对应的云端记忆。"))
                .child(
                    Checkbox::new("confirm-clear-user-memory")
                        .label(label(&["clear", "confirm"]))
                        .checked(self.confirmed)
                        .disabled(self.busy || self.revision.is_null())
                        .on_click(cx.listener(|s, value: &bool, _, cx| {
                            s.confirmed = *value;
                            cx.notify();
                        })),
                )
                .when(self.loading, |v| {
                    v.child(form::status(&label(&["clear", "loading"]), false, cx))
                });
        }
        if let Some(error) = &self.error {
            body = body.child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(form::status(error, true, cx).flex_1())
                    .when(!forget, |v| {
                        v.child(
                            Button::new("refresh-memory-clear-revision")
                                .ghost()
                                .size_9()
                                .rounded(px(26.))
                                .icon(IconName::RefreshCw)
                                .accessibility_label(label(&["clear", "refresh"]))
                                .tooltip(label(&["clear", "refresh"]))
                                .disabled(self.busy)
                                .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
                        )
                    }),
            );
        }
        body.child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("cancel-delete-memory")
                        .outline()
                        .h_9()
                        .px_3()
                        .rounded(px(26.))
                        .label(label(&[
                            namespace,
                            if forget { "forgetCancel" } else { "cancel" },
                        ]))
                        .disabled(self.busy)
                        .on_click(|_, w, cx| w.close_dialog(cx)),
                )
                .child(
                    Button::new("confirm-delete-memory")
                        .danger()
                        .h_9()
                        .px_3()
                        .rounded(px(26.))
                        .icon(IconName::Trash)
                        .label(label(&[namespace, if forget {"forget"} else if self.busy {"clearing"} else {"submit"}]))
                        .disabled(
                            self.busy
                                || self.loading
                                || self.revision.is_null()
                                || (!forget && !self.confirmed),
                        )
                        .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
                ),
        )
    }
}
