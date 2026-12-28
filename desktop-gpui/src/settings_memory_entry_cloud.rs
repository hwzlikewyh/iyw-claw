use super::*;

impl Entries {
    pub(super) fn cloud_controls(&self, (i, entry): (usize, &Value), cx: &Context<Self>) -> Option<Div> {
        let key = entry["cloudKey"].as_str().filter(|s| !s.is_empty())?;
        let parent = self.owner.upgrade()?;
        let cloud = &parent.read(cx).account;
        if cloud.status.is_null() {
            return None;
        }
        let restore = entry["cloudWithdrawn"] == true;
        let state = cloud_state(entry, restore);
        let caption = label(&["cloud", state]);
        let action = label(&["cloud", if restore { "restore" } else { "withdraw" }]);
        let c = Colors::get(cx);
        let request = json!({"operation":if restore{"restore"}else{"withdraw"},"key":key,"version":cloud.status["version"]});
        let locked = self.disabled(cx)
            || cloud.failed
            || cloud.busy
            || cloud.status["state"] != "ready"
            || !self.editors.is_empty();
        Some(
            h_flex()
                .min_w_0()
                .flex_wrap()
                .gap_1()
                .text_xs()
                .text_color(c.muted_fg)
                .child(cloud_icon(restore, c))
                .child(caption)
                .child(
                    Button::new(("memory-cloud", i))
                        .link()
                        .h_auto()
                        .p_0()
                        .px_1()
                        .text_xs()
                        .accessibility_label(action.clone())
                        .label(action.clone())
                        .disabled(locked)
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.confirm_cloud((&action, restore, request.clone()), w, cx);
                        })),
                ),
        )
    }
    fn confirm_cloud(
        &self,
        (action, restore, request): (&str, bool, Value),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prompt_key = if restore {
            "restorePrompt"
        } else {
            "withdrawPrompt"
        };
        let prompt = w.prompt(
            PromptLevel::Warning,
            action,
            Some(&label(&["cloud", prompt_key])),
            &["取消", action],
            cx,
        );
        let owner = self.owner.clone();
        cx.spawn(async move |_, cx| {
            if prompt.await.ok() == Some(1) {
                let _ = owner.update(cx, |s, cx| s.cloud_action(request, cx));
            }
        })
        .detach();
    }
}

fn cloud_state(entry: &Value, restore: bool) -> &'static str {
    if restore {
        "local"
    } else if entry["cloudOnly"] == true {
        "remote"
    } else {
        "synced"
    }
}

fn cloud_icon(restore: bool, c: Colors) -> Icon {
    let (icon, color) = if restore {
        (IconName::CloudOff, c.muted_fg)
    } else {
        (IconName::Cloud, c.primary)
    };
    Icon::from(icon).size_3().text_color(color)
}
