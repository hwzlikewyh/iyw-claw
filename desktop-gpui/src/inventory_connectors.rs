use super::*;
use super::actions::Change;
use std::time::Duration;

const READY_TTL: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
pub(super) struct Connector {
    pub(super) id: String,
    display_name: Option<String>,
    #[serde(default)]
    spec: Metadata,
    #[serde(skip)]
    checking: bool,
    #[serde(skip)]
    result: Option<Result<Check, String>>,
    #[serde(skip)]
    expiry: Option<Task<()>>,
}
#[derive(Default, Deserialize)]
struct Metadata { iyw_market: Option<Auth> }
#[derive(Deserialize)]
struct Auth { auth_mode: Option<String>, cli_auth: Option<Cli> }
#[derive(Deserialize)]
struct Cli { plan: Option<LoginPlan> }
#[derive(Deserialize)]
struct LoginPlan { logout: Option<serde::de::IgnoredAny> }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Check { state: String, tool_count: Option<usize> }

impl Connector {
    fn name(&self) -> &str {
        self.display_name.as_deref().filter(|v| !v.is_empty()).unwrap_or(&self.id)
    }
    fn auth(&self) -> Option<&str> {
        self.spec.iyw_market.as_ref()?.auth_mode.as_deref()
    }
    fn can_logout(&self) -> bool {
        self.auth() == Some("cli") && self.spec.iyw_market.as_ref().and_then(|v| v.cli_auth.as_ref())
            .and_then(|cli| cli.plan.as_ref()).is_some_and(|plan| plan.logout.is_some())
    }
    fn feedback(&self) -> (&'static str, Option<String>) {
        if self.checking { return ("正在检查连接…", None); }
        let Some(Ok(check)) = &self.result else {
            return if matches!(self.auth(), Some("cli" | "oauth")) { ("待会话验证", None) } else { ("已配置", None) };
        };
        let (status, hint) = match check.state.as_str() {
            "ready" => ("连接检查通过", "已完成 MCP 初始化和工具发现，使用时仍会重新验证。运行中的对话请重连。"),
            "authentication_required" => ("需要登录", "认证未通过或已失效，请完成登录后重新检查。"),
            "failed" => ("连接失败", "MCP 初始化或工具发现失败，请检查服务、参数和账号权限。"),
            _ => ("待会话验证", "当前环境无法独立验证 MCP 连接，实际可用性由会话运行时检查。"),
        };
        (status, Some(check.tool_count.map_or_else(|| hint.to_owned(), |n| format!("{hint} · {n} 个工具"))))
    }
    fn item(&self) -> Item {
        Item { section: "connectors", id: self.id.clone(), name: self.name().into(),
            local_scope: Some("global".into()), ..Default::default() }
    }
}

impl Market {
    pub(super) fn connector_list(&self, inv: &Inventory, query: &str, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        let mut list = v_flex().id("local-connectors").flex_1().min_h_0().overflow_y_scroll().gap_2().pt_3();
        let mut empty = true;
        for (idx, row) in inv.connectors.iter().enumerate() {
            if !query.is_empty() && !row.name().to_lowercase().contains(query) && !row.id.to_lowercase().contains(query) {
                continue;
            }
            empty = false;
            list = list.child(self.connector_card(row, idx, cx));
        }
        list.when(empty, |v| v.child(div().text_sm().py_8().text_center().text_color(c.muted_fg)
            .child("还没有安装可选连接器"))).into_any_element()
    }

    fn connector_card(&self, row: &Connector, idx: usize, cx: &Context<Self>) -> Div {
        let (status, hint) = row.feedback();
        let disabled = self.refreshing() || self.reference.busy() || row.checking;
        let c = Colors::get(cx);
        let id = row.id.clone();
        let item = row.item();
        let check_id = id.clone();
        let summary = v_flex().flex_1().min_w(px(144.)).gap_1()
            .child(div().text_sm().font_weight(FontWeight::BOLD).child(row.name().to_owned()))
            .child(div().text_xs().text_color(c.muted_fg).child("请在对话输入框的连接器菜单中开启。"));
        let badge = h_flex().id(("connector-status",idx)).role(Role::Status).h_5().px_2().text_xs()
            .rounded_full().border_1().border_color(c.border).bg(cx.theme().input.opacity(0.3)).child(status);
        let controls = h_flex().flex_wrap().gap_3().child(summary).child(badge)
            .child(action(("check-connector",idx), "检查连接", disabled)
                .on_click(cx.listener(move |s, _, _, cx| s.inspect_connector(check_id.clone(), false, cx))))
            .children(self.auth_actions(row, (idx, disabled), cx))
            .child(Button::new(("use-connector",idx)).small().primary().rounded_full().h_8().px_3()
                .label("用于当前对话").disabled(disabled)
                .on_click(cx.listener(move |s, _, w, cx| s.apply_reference((item.clone(), None), w, cx))))
            .child(action(("remove-connector",idx), "卸载", disabled)
                .on_click(cx.listener(move |s, _, w, cx| s.confirm_inventory(Change::Remove(id.clone()), w, cx))));
        v_flex().w_full().min_w_0().flex_shrink_0().gap_3().border_1().border_color(c.border)
            .rounded(px(10.)).p_4().child(controls)
            .when_some(hint, |v, text| v.child(div().text_xs().text_color(c.muted_fg).child(text)))
            .when_some(row.result.as_ref().and_then(|v| v.as_ref().err()), |v, error| {
                v.child(div().text_sm().text_color(c.danger()).child(error.clone()))
            })
    }

    fn auth_actions(&self, row: &Connector, (idx, disabled): (usize, bool), cx: &Context<Self>) -> Vec<Button> {
        if !matches!(row.auth(), Some("cli" | "oauth")) { return vec![]; }
        let label = if matches!(&row.result, Some(Ok(check)) if check.state == "ready") {
            "重新登录"
        } else { "继续完成设置" };
        let browser = row.auth() == Some("oauth");
        let server = row.id.clone();
        let mut buttons = vec![action(("setup-connector",idx),label,disabled)
            .on_click(cx.listener(move |s, _, w, cx| {
                if browser { s.authorize_connector(server.clone(), w, cx); }
                else { s.navigate("section=connectors&action=installed", w, cx); }
            }))];
        if row.can_logout() {
            let id = row.id.clone();
            buttons.push(action(("disconnect-connector",idx),"断开账号",disabled)
                .on_click(cx.listener(move |s, _, _, cx| s.inspect_connector(id.clone(), true, cx))));
        }
        buttons
    }

    pub(in crate::workspace_pages::market) fn inspect_connector(&mut self, id: String, logout: bool, cx: &mut Context<Self>) {
        if self.refreshing() || self.reference.busy() { return; }
        let Some(inv) = &mut self.inventory else { return };
        let Some(row) = inv.connectors.iter_mut().find(|v| v.id == id) else { return };
        if row.checking || logout && !row.can_logout() { return; }
        row.expiry = None;
        row.checking = true;
        row.result = None;
        let api = self.api.clone();
        let key = id.clone();
        row.expiry = Some(cx.spawn(async move |market, cx| {
            let result = cx.background_executor().spawn(async move {
                api.require_account()?;
                if logout { api.call::<Value>("mcp_cli_logout", json!({"serverId":key}))?; }
                api.call::<Check>("mcp_connector_check", json!({"serverId":key}))
            }).await;
            let ready = result.as_ref().is_ok_and(|check| check.state == "ready");
            let Ok(()) = market.update(cx, |s, cx| {
                if let Some(row) = s.local_connector(&id) {
                    row.checking = false;
                    row.result = Some(result.map_err(public_error));
                    cx.notify();
                }
            }) else { return };
            if !ready { return; }
            cx.background_executor().timer(READY_TTL).await;
            let _ = market.update(cx, |s, cx| {
                if let Some(row) = s.local_connector(&id) { row.result = None; cx.notify(); }
            });
        }));
        cx.notify();
    }

    fn local_connector(&mut self, id: &str) -> Option<&mut Connector> {
        self.inventory.as_mut()?.connectors.iter_mut().find(|v| v.id == id)
    }
}

fn action(id: (&'static str, usize), label: &'static str, disabled: bool) -> Button {
    Button::new(id).small().outline().rounded_full().h_8().px_3().label(label).disabled(disabled)
}
