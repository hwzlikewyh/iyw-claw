use super::*;
impl Agents {
    pub(super) fn version_actions(&self, disabled: bool, cx: &Context<Self>) -> Div {
        let owner = cx.weak_entity();
        let versions = self.history.clone();
        let choose = Button::new("choose-agent-version")
            .h_8()
            .px_3()
            .min_w(rems(10.))
            .text_sm()
            .line_height(rems(1.25))
            .rounded(px(8.))
            .outline()
            .label(if self.version.is_empty() {
                label(&["versionCenter", "selectVersion"])
            } else {
                let recommended = self
                    .history
                    .iter()
                    .any(|v| v["version"] == self.version && v["recommended"] == true);
                format!(
                    "{}{}",
                    self.version,
                    if recommended { " · 推荐" } else { "" }
                )
            })
            .disabled(disabled)
            .dropdown_menu(move |mut menu, _, _| {
                for version in &versions {
                    let value = version["version"].as_str().unwrap_or_default().to_owned();
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(format!(
                            "{}{}",
                            value,
                            if version["recommended"] == true {
                                " · 推荐"
                            } else {
                                ""
                            }
                        ))
                        .on_click(move |_, _, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                s.version = value.clone();
                                cx.notify();
                            });
                        }),
                    );
                }
                menu.max_h(px(300.)).scrollable(true)
            });
        let installed = self.installed(&self.version);
        let active = self.inventory()["activeVersion"] == self.version;
        let pinned = self.inventory()["pinnedVersion"] == self.version;
        let can_pin = pinned
            || (active
                && self
                    .history
                    .iter()
                    .any(|i| i["version"] == self.version && i["pinnable"] == true));
        let rollback = self.inventory()["lastKnownGoodVersion"]
            .as_str()
            .is_some_and(|v| self.inventory()["activeVersion"] != v && self.installed(v));
        h_flex().flex_wrap().gap_2().child(choose)
            .when(!active,|row|row.child(Button::new("activate-version").h_8().px_3().text_sm().line_height(rems(1.25)).rounded(px(26.)).outline().icon(if installed{IconName::Shuffle}else{IconName::Download}).label(if installed{"切换"}else{"安装"})
                .disabled(disabled||self.version.is_empty()).on_click(cx.listener(move|s,_,w,cx|{
                    s.operate(if installed{"agent_version_center_switch_agent"}else{"agent_version_center_install_agent"},json!({"agentType":s.selected,"version":s.version}),w,cx);
                }))))
            .child(Button::new("pin-agent-version").h_8().px_3().text_sm().line_height(rems(1.25)).rounded(px(26.)).ghost().icon(if pinned{IconName::PinOff}else{IconName::Pin}).label(if pinned{"取消固定"}else{"固定"}).disabled(disabled||!can_pin)
                .on_click(cx.listener(move|s,_,w,cx|s.operate("agent_version_center_set_agent_pin",json!({"agentType":s.selected,"version":if pinned{Value::Null}else{json!(s.version)},"channel":s.inventory()["updateChannel"]}),w,cx))))
            .child(Button::new("rollback-agent-version").h_8().px_3().text_sm().line_height(rems(1.25)).rounded(px(26.)).ghost().icon(IconName::RotateCcw).label("回退").disabled(disabled||!rollback)
                .on_click(cx.listener(|s,_,w,cx|s.operate("agent_version_center_rollback_agent",json!({"agentType":s.selected}),w,cx))))
    }
}
