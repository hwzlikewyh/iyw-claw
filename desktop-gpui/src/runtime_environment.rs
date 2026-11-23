use super::*;
use gpui_kit::component::{button::Button, spinner::Spinner, Disableable, Sizable};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    phase: String,
    components: Vec<Component>,
    offline: bool,
    writer_busy: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Component {
    component_id: String,
    version: String,
    installed: bool,
    active: bool,
    last_error: Option<String>,
}
impl Component {
    fn ready(&self) -> bool {
        self.installed && self.active
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Busy {
    Check,
    Repair,
}
pub(crate) struct RuntimeEnvironment {
    api: Service,
    report: Option<Report>,
    busy: Option<Busy>,
    error: Option<String>,
    repaired: bool,
}
impl RuntimeEnvironment {
    pub(crate) fn new(api: Service) -> Self {
        Self {
            api,
            report: None,
            busy: None,
            error: None,
            repaired: false,
        }
    }
    pub(crate) fn check(&mut self, cx: &mut Context<Self>) {
        self.request(Busy::Check, cx);
    }
    fn request(&mut self, action: Busy, cx: &mut Context<Self>) {
        if self.busy.is_some()
            || (action == Busy::Repair && self.report.as_ref().is_some_and(|r| r.writer_busy))
        {
            return;
        }
        self.busy = Some(action);
        self.repaired = false;
        self.error = None;
        let client = self.api.clone();
        cx.spawn(async move|view,cx|{
            let (report,error)=cx.background_executor().spawn(async move{
                let result=match action{Busy::Check=>client.call("bootstrap_init_status",json!({})),
                    Busy::Repair=>client.call("bootstrap_initialize",json!({"taskId":uuid::Uuid::new_v4().to_string(),"channel":"stable","repair":true}))};
                match result{Ok(report)=>(Some(report),None), Err(e) if action==Busy::Repair=>(client.call("bootstrap_init_status",json!({})).ok(),Some(e)),
                    Err(e)=>(None,Some(e))}
            }).await;
            let _=view.update(cx,|s,cx|{
                s.busy=None;s.error=error;
                if let Some(report)=report{
                    let report:Report=report;
                    s.repaired=action==Busy::Repair && s.error.is_none() && report.phase=="ready";s.report=Some(report);
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }
    fn summary(&self) -> &'static str {
        if self.busy == Some(Busy::Check) {
            "正在检测运行环境…"
        } else {
            match &self.report {
                None => "暂时无法获取运行环境状态。",
                Some(r) if r.phase == "ready" => "运行环境已就绪。",
                _ => "部分组件需要处理，可修复环境后重试。",
            }
        }
    }
}
#[path = "runtime_environment_view.rs"]
mod view;
