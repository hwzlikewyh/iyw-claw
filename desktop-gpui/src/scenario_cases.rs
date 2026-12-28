use super::*;
use crate::{
    appearance::Colors, motion::DialogLayout, native_dialog::NativeDialog, service::Service,
    sidebar_controls::icon,
};
use gpui_kit::{assets::IconName, base::Button, component::Icon};
use iyw_claw_lib::commands::scenario_cases::{ScenarioCase, ScenarioCaseAsset, ScenarioCaseDetail};
use std::{rc::Rc, time::Duration};

#[path = "scenario_case_assets.rs"]
mod assets;
#[path = "scenario_case_covers.rs"]
mod covers;
#[path = "scenario_case_view.rs"]
mod view;

struct Cases {
    owner: WeakEntity<Workspace>,
    api: Service,
    modal: Option<WeakEntity<NativeDialog>>,
    title: String,
    items: Vec<(ScenarioCase, FocusHandle)>,
    selected: Option<usize>,
    list_scroll: ScrollHandle,
    back_focus: FocusHandle,
    detail: Option<ScenarioCaseDetail>,
    assets: assets::Assets,
    request: Option<Task<()>>,
    failed: bool,
    notice: Option<String>,
}

impl Workspace {
    pub(super) fn case_entry(
        &self,
        size: WelcomeSize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let category = &self.home.category;
        if !self.home.catalog.cases.iter().any(|c| &c.category_key == category) {
            return None;
        }
        let entry = covers::entry(size, w, cx).on_click(cx.listener(|s, _, w, cx| s.open_cases(w, cx)));
        Some(h_flex().w_full().justify_center().child(entry))
    }

    fn cases_title(&self) -> Option<String> {
        let catalog = self.home.scenarios.as_ref()?.as_ref().ok()?;
        let category = &self.home.category;
        let name = catalog["categories"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| item["key"] == *category)
            .and_then(|item| item["displayName"].as_str())
            .unwrap_or_default();
        Some(format!("{name}相关案例"))
    }

    fn open_cases(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let Some(title) = self.cases_title() else { return };
        let category = &self.home.category;
        let items: Vec<_> = self
            .home
            .catalog
            .cases
            .iter()
            .filter(|case| &case.category_key == category)
            .map(|case| (case.clone(), cx.focus_handle()))
            .collect();
        let Some((_, first)) = items.first() else { return };
        let focus = first.clone();
        let owner = cx.entity();
        let panel = cx.new(|cx| {
            cx.subscribe_in(&owner, w, |s: &mut Cases, _, _: &crate::announcement::AccountChanged, w, cx| {
                s.back(w, cx);
                s.close(w, cx);
            })
            .detach();
            Cases {
                owner: owner.downgrade(),
                api,
                modal: None,
                items,
                title,
                selected: None,
                detail: None,
                assets: Default::default(),
                request: None,
                failed: false,
                notice: None,
                back_focus: cx.focus_handle(),
                list_scroll: ScrollHandle::new(),
            }
        });
        self.show_cases((panel, focus), w, cx);
    }

    fn show_cases(
        &mut self,
        (panel, focus): (Entity<Cases>, FocusHandle),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let body = panel.clone();
        let modal = self.open_native_dialog(
            (
                DialogLayout::ScenarioCases,
                "相关案例",
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        );
        panel.update(cx, |s, _| s.modal = Some(modal.downgrade()));
        w.focus(&focus, cx);
    }

    fn apply_case(
        &mut self,
        detail: &ScenarioCaseDetail,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<FocusHandle, String> {
        if self.pending || self.busy || self.controls.saving.is_some() || self.selected.is_some() {
            return Err("当前对话已变化，请返回新对话重试。".into());
        }
        let mut item = serde_json::to_value(&detail.scenario).map_err(|_| "案例模板无法读取")?;
        let prompt = detail.prompt_template.trim();
        if !prompt.is_empty() {
            item["promptTemplate"] = prompt.into();
        }
        let content = crate::scenario_content::content(&item, &self.agent)
            .map_err(|_| "案例模板无法读取，请重新加载。")?;
        if let Some(model) = detail.case.model.as_deref().filter(|id| !id.is_empty()) {
            let catalog = self.controls.catalogs.get(&self.agent);
            if !catalog.is_some_and(|c| c.error.is_none() && c.models.iter().any(|m| m.id == model)) {
                self.load_models(false, cx);
                return Err(format!(
                    "案例指定模型不可用，当前智能体无法使用 {model}，请检查模型权限或切换智能体后重试。"
                ));
            }
            if self.selector_selection().values.get("model").is_none_or(|id| id != model) {
                self.set_selector("model".into(), model.to_owned(), cx);
            }
        }
        self.set_draft_content(content, w, cx);
        self.status.clear();
        Ok(self.draft.read(cx).focus_handle(cx))
    }
}

impl Cases {
    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }

    fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.request = None;
        self.detail = None;
        self.assets = Default::default();
        self.notice = None;
        self.failed = false;
        if let Some(index) = self.selected.take() {
            w.focus(&self.items[index].1, cx);
        }
        cx.notify();
    }

    fn select(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(index);
        self.assets = Default::default();
        self.reload(w, cx);
    }

    fn reload(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.selected else { return };
        w.focus(&self.back_focus, cx);
        let id = self.items[index].0.id.clone();
        let api = self.api.clone();
        self.detail = None;
        self.assets.clear_previews();
        self.failed = false;
        self.notice = None;
        self.request = Some(cx.spawn_in(w, async move |view, cx| loop {
            let reply = api
                .read_async::<ScenarioCaseDetail>(
                    cx.background_executor(),
                    "scenario_case_detail",
                    serde_json::json!({"id":id}),
                )
                .await;
            let next = view.update_in(cx, |s, w, cx| {
                if s.selected != Some(index) || s.closing(cx) {
                    return None;
                }
                s.apply_detail(reply, w, cx)
            });
            let Ok(Some(delay)) = next else { break };
            cx.background_executor().timer(delay).await;
        }));
        cx.notify();
    }

    fn closing(&self, cx: &App) -> bool {
        self.modal.as_ref().and_then(WeakEntity::upgrade).is_none_or(|m| m.read(cx).is_closing())
    }

    fn apply_detail(
        &mut self,
        reply: Result<ScenarioCaseDetail, String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Duration> {
        let selected = &self.items[self.selected?].0;
        let detail = reply.ok().filter(|d| {
            d.case.id == selected.id
                && d.case.scenario_id == d.scenario.id
                && d.case.category_key == selected.category_key
        });
        cx.notify();
        let Some(mut detail) = detail else {
            self.fail_detail();
            return None;
        };
        if !assets::validate(&mut detail.assets) {
            self.fail_detail();
            return None;
        }
        let delay = refresh_delay(&detail.assets);
        self.assets.update(&detail.assets, cx);
        self.detail = Some(detail);
        self.mount(w, cx);
        delay
    }

    fn fail_detail(&mut self) {
        eprintln!("案例详情或素材地址不可用");
        self.failed = true;
        self.detail = None;
        self.assets.clear_previews();
    }

    fn make_same(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(detail) = &self.detail else { return };
        if self.closing(cx) {
            return;
        }
        let result = self.owner.update(cx, |s, cx| s.apply_case(detail, w, cx));
        match result {
            Ok(Ok(focus)) => {
                if let Some(modal) = &self.modal {
                    let _ = modal.update(cx, |s, _| s.return_focus_to(focus));
                }
                self.close(w, cx);
            }
            Ok(Err(error)) => {
                self.notice = Some(error);
                cx.notify();
            }
            Err(_) => self.close(w, cx),
        }
    }
}

fn refresh_delay(assets: &[ScenarioCaseAsset]) -> Option<Duration> {
    const EARLY: i64 = 60;
    const MIN_DELAY: i64 = 5;
    let expires = assets
        .iter()
        .filter_map(|asset| chrono::DateTime::parse_from_rfc3339(&asset.expires_at).ok())
        .min()?;
    let seconds = expires.timestamp() - chrono::Utc::now().timestamp();
    Some(Duration::from_secs((seconds - EARLY).max(MIN_DELAY) as u64))
}
