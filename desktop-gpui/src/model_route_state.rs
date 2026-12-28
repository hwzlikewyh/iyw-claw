use super::{routes::*, *};
use serde_json::json;

const ROUTE_ERROR: &str = "路由切换失败，请重新选择。";

#[derive(Default)]
pub(crate) struct Routes {
    pub(super) choice: Choice,
    pub(super) revision: u64,
    pub(super) error: Option<&'static str>,
    pub(super) notice: Option<Subscription>,
    pub(crate) saving: bool,
    known: bool,
    selection_request: u64,
}

impl crate::selector_state::Controls {
    pub(crate) fn group_name(&self, agent: &str) -> Option<String> {
        let id = self.routes.choice.group.as_deref()?;
        Some(self.catalogs.get(agent)?.routes.group(id)?.name.clone())
    }

    pub(crate) fn group_covers(&self, agent: &str, model: &str) -> bool {
        let Some(id) = self.routes.choice.group.as_deref() else { return false };
        self.catalogs.get(agent).and_then(|c| c.routes.group(id))
            .is_some_and(|group| group.models.iter().any(|item| item == model))
    }
}

impl Routes {
    pub(super) fn channel<'a>(&self, options: &'a Options) -> Option<&'a Channel> {
        let current = self.choice.channel.as_ref()?;
        options.channels.iter().find(|c| &c.id == current)
    }

    pub(super) fn requires_clear(&self, changed: bool) -> bool {
        changed && (!self.known || self.choice.group.is_some() || self.choice.channel.is_some())
    }
}

impl Workspace {
    pub(crate) fn refresh_routes(&mut self, cx: &mut Context<Self>) {
        if !self.home.account.profile.logged_in || self.home.account.profile.workspace_pending {
            return;
        }
        let routes = &mut self.controls.routes;
        if routes.saving {
            return;
        }
        routes.selection_request += 1;
        let ticket = (self.controls.epoch, routes.selection_request);
        self.run(
            cx,
            |api| api.call::<Choice>("iyw_route_selection_get", json!({})),
            move |s, result, _| {
                let routes = &mut s.controls.routes;
                if ticket != (s.controls.epoch, routes.selection_request) {
                    return;
                }
                match result {
                    Ok(choice) => {
                        routes.choice = choice;
                        routes.known = true;
                        routes.error = None;
                        if s.controls.error.as_deref() == Some(ROUTE_ERROR) {
                            s.controls.error = None;
                        }
                        routes.revision += 1;
                    }
                    Err(_) => {
                        routes.known = false;
                        eprintln!("本机路由选择读取失败，保留上次确认值");
                    }
                }
            },
        );
    }

    pub(super) fn save_route(
        &mut self,
        choice: Choice,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
    ) {
        let routes = &mut self.controls.routes;
        if routes.saving || self.api.is_none() {
            return;
        }
        if self.controls.error.as_deref() == Some(ROUTE_ERROR) {
            self.controls.error = None;
        }
        if routes.known && routes.choice == choice {
            routes.error = None;
            return apply(self, cx);
        }
        routes.selection_request += 1;
        routes.saving = true;
        routes.error = None;
        routes.revision += 1;
        let ticket = (self.controls.epoch, routes.selection_request);
        let input = json!(choice);
        self.run(
            cx,
            move |api| api.call::<Choice>("iyw_route_selection_set", input),
            move |s, result, cx| {
                let routes = &mut s.controls.routes;
                if ticket != (s.controls.epoch, routes.selection_request) {
                    return;
                }
                routes.saving = false;
                routes.revision += 1;
                routes.known = result.is_ok();
                if let Ok(confirmed) = result {
                    routes.choice = confirmed;
                    if routes.choice == choice {
                        return apply(s, cx);
                    }
                }
                eprintln!("网关未确认本次路由选择，保留已确认的模型");
                routes.error = Some(ROUTE_ERROR);
                s.controls.error = Some(ROUTE_ERROR.into());
            },
        );
        cx.notify();
    }
}

impl ModelPicker {
    pub(super) fn price(&self, model: &Model, details: bool, cx: &App) -> Option<f64> {
        let owner = self.owner.upgrade()?;
        let controls = &owner.read(cx).controls;
        let routes = &controls.routes;
        if routes.choice.group.is_some() || !details && routes.choice.channel.is_none() {
            return model.multiplier;
        }
        controls.catalogs.get(&self.scope.0)?
            .routes
            .models
            .get(&model.id)
            .and_then(|options| {
                routes.channel(options).and_then(|ch| ch.multiplier).or(options.default_multiplier)
            })
            .or(model.multiplier)
    }

    pub(super) fn choose_route(&mut self, next: Choice, w: &mut Window, cx: &mut Context<Self>) {
        let _ = self.owner.update(cx, |s, cx| {
            if s.controls.epoch != self.revision.account || !s.picker_active(self.member, &self.scope) {
                return;
            }
            if s.pending || s.busy || s.delivery.dispatching(s.tab_id()) || s.controls.saving.is_some() {
                return;
            }
            s.save_route(next, cx, |_, _| {});
        });
        self.behavior = None;
        self.focus_search(w, cx);
        cx.notify();
    }
}
