use super::*;

#[derive(Clone)]
pub(super) enum Change {
    Toggle(String, bool),
    TakeOver(String, String),
    Repair,
    Remove(String),
}

#[derive(Deserialize)]
struct Receipt { snapshot: Snapshot, error: Option<String> }

impl Change {
    fn apply(self, api: &Service, (scope, skill, revision): (&Scope, &(String, String), &str)) -> Result<Receipt, String> {
        api.require_account()?;
        match self {
            Self::Toggle(agent, on) => {
                let result: Value = api.call("skill_activation_set", json!({"request":{
                    "skillId":skill.1, "scope":skill.0, "agentType":agent, "enabled":on,
                    "workspacePath":scope.path, "syncMode":null, "expectedRevision":revision
                }}))?;
                let error = result["error"].as_str().map(str::to_owned).or_else(||
                    (result["actualEnabled"] != on).then(|| "技能启用状态与请求不一致，请重新检查。".to_owned()));
                let snapshot = api.call("skill_inventory_list", json!({"workspacePath":scope.path}))?;
                Ok(Receipt { snapshot, error })
            }
            Self::TakeOver(path, agent) => api.call("skill_take_over", json!({"request":{
                "skillId":skill.1, "agentType":agent, "sourcePath":path,
                "workspacePath":scope.path, "expectedRevision":revision, "syncMode":null
            }})),
            Self::Repair => api.call("skill_reconcile", json!({"request":{"workspacePath":scope.path,"agentType":null}})),
            Self::Remove(_) => Err("该操作不适用于技能。".into()),
        }
    }
}

impl Market {
    pub(super) fn change_skill(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(inv) = &self.inventory else { return };
        let Some(skill) = inv.selected_skill() else { return };
        let Some(scope) = inv.scope.clone() else { return };
        if self.refreshing() || !self.current_inventory(&scope, cx) { return; }
        let key = skill.key();
        let revision = inv.revision.clone();
        let api = self.api.clone();
        self.set_inventory_busy(cx);
        cx.spawn(async move |market, cx| {
            let target = scope.clone();
            let result = cx.background_executor().spawn(async move {
                change.apply(&api, (&target, &key, &revision))
            }).await;
            let _ = market.update(cx, |s, cx| {
                let current = s.current_inventory(&scope, cx);
                let Some(inv) = &mut s.inventory else { return };
                inv.busy = false;
                let result = match result {
                    Ok(receipt) if current => inv.accept(receipt.snapshot).and_then(|_| {
                        receipt.error.map_or(Ok(()), Err)
                    }),
                    Ok(_) => Err("工作区已切换，请重新加载。".into()),
                    Err(error) => Err(error),
                };
                inv.error = result.err().map(public_error);
                if inv.error.is_some() { eprintln!("技能管理操作未确认，需刷新库存"); }
                cx.notify();
            });
        }).detach();
    }

    fn set_inventory_busy(&mut self, cx: &mut Context<Self>) {
        if let Some(inv) = &mut self.inventory {
            inv.busy = true;
            inv.error = None;
            cx.notify();
        }
    }

    pub(super) fn remove_connector(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(inv) = &self.inventory else { return };
        let Some(scope) = inv.scope.clone() else { return };
        if self.refreshing() || !self.current_inventory(&scope, cx)
            || !inv.connectors.iter().any(|row| row.id == id) { return; }
        let api = self.api.clone();
        self.set_inventory_busy(cx);
        cx.spawn(async move |market, cx| {
            let result = cx.background_executor().spawn(async move {
                api.require_account()?;
                api.call::<bool>("mcp_remove_server", json!({"serverId":id, "apps":null}))
            }).await;
            let _ = market.update(cx, |s, cx| {
                let current = s.current_inventory(&scope, cx);
                let Some(inv) = &mut s.inventory else { return };
                inv.busy = false;
                match result {
                    Ok(true) if current => s.refresh_inventory(cx),
                    Ok(_) => inv.error = Some("未确认卸载结果，请刷新列表。".into()),
                    Err(error) => inv.error = Some(public_error(error)),
                }
                cx.notify();
            });
        }).detach();
    }
}
