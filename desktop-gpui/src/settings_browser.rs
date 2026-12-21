use super::*;
use crate::workspace_settings::event_feed::Feed;
use gpui_kit::assets::IconName;
use serde::Deserialize;
#[path = "settings_browser_install.rs"]
mod installation;

#[derive(Default)]
pub(super) struct Engine {
    state: Option<Settings>,
    installed: Option<bool>,
    busy: Option<Action>,
    error: Option<String>,
    progress: Option<Entity<Feed>>,
    watch: Option<Subscription>,
    pending_check: Option<Task<()>>,
    refresh_after_save: bool,
    visibility_saving: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    can_switch: Option<bool>,
    full_browser_enabled: bool,
    full_browser_installed: bool,
    active_engine: String,
    pending: bool,
    full_browser_error: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Read,
    Save(bool),
}

impl Action {
    fn load(self, api:&Service)->(Result<Settings,String>,Option<bool>){
        let result=self.request(api);
        let fallback=self==Action::Read && result.is_err();
        (result,fallback.then(||installed_components(api)).flatten())
    }
    fn request(self, api: &Service) -> Result<Settings, String> {
        match self {
            Self::Read => api.call("browser_get_engine_settings", json!({})),
            Self::Save(enabled) => api.call("browser_set_full_engine", json!({"enabled":enabled})),
        }
    }
}

fn installed_components(api: &Service) -> Option<bool> {
    let report = api.call::<Value>("bootstrap_init_status", json!({})).ok()?;
    let rows = report["components"].as_array()?;
    let ready = |id: &str| {
        let row = rows.iter().find(|row| row["componentId"] == id)?;
        Some(row["installed"].as_bool()? && row["active"].as_bool()?)
    };
    Some(ready("chromix")? && ready("agent-browser")?)
}

impl Engine {
    fn can_switch(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|s| s.can_switch.unwrap_or(true))
    }
}

impl General {
    pub(super) fn check_engine(&mut self, cx: &mut Context<Self>) {
        self.run_engine(Action::Read, cx);
    }

    fn run_engine(&mut self, action: Action, cx: &mut Context<Self>) {
        if matches!(action, Action::Save(_)) && !self.engine.can_switch() {
            return;
        }
        if self.engine.busy.is_some() || (action != Action::Read && self.engine.state.is_none()) {
            return;
        }
        self.engine.pending_check = None;
        self.engine.busy = Some(action);
        self.engine.error = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let (result, installed) = cx
                .background_executor()
                .spawn(async move {
                    action.load(&api)
                })
                .await;
            let _ = view.update(cx, |page, cx| {
                let engine = &mut page.engine;
                engine.busy = None;
                match result {
                    Ok(state) => {
                        engine.installed = Some(state.full_browser_installed);
                        engine.error = state.full_browser_error.clone();
                        engine.state = Some(state);
                    }
                    Err(_) if action == Action::Read => {
                        engine.state = None;
                        engine.installed = installed;
                        engine.error = Some(
                            "当前服务未提供可用的内核管理接口，暂时无法切换或修复完整浏览器。"
                                .into(),
                        );
                    }
                    Err(error) => engine.error = Some(error),
                }
                if std::mem::take(&mut engine.refresh_after_save) {
                    page.check_engine(cx);
                } else {
                    page.check_pending_engine(cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn browser(&self, cx: &Context<Self>) -> Div {
        let visible = !crate::display_preferences::Display::browser_hidden(cx);
        let toggle = Switch::new("browser-visible")
            .accessibility_label(label("browserVisible", "显示内置浏览器"))
            .checked(visible)
            .disabled(self.engine.visibility_saving)
            .on_click(cx.listener(|s, value, _, cx| s.change_visibility(*value, cx)));

        let body = v_flex()
            .child(form::row(label("browserVisible", "显示内置浏览器"), label("browserDescription", "显示用户与 Agent 共用的内置浏览器。默认使用轻量浏览器；关闭后暂停内置浏览器使用。"), toggle, cx))
            .child(self.engine_toggle(cx))
            .child(self.active_engine(cx))
            .child(self.install_engine(cx))
            .child(engine_row((label("browserDataTitle", "登录与网站数据"), if self.engine.can_switch() {
                label("browserDataDescription", "网站数据持久保存，用户和 Agent 共用。同次运行切换内核时尝试迁移普通 Cookie，缓存及其他网站存储分别维护。")
            } else {
                "网站登录状态和浏览数据保存在本机的 WebView 配置目录。"
            }), engine_status(label("browserDataPersistent", "保留登录状态"), cx), cx))
            .when_some(self.engine.error.as_ref(), |v, error| {
                v.child(h_flex().px_4().pb_3().gap_2().items_center()
                    .child(form::status(error, true, cx).flex_1().min_w_0().text_xs())
                    .child(Button::new("browser-engine-retry").small().ghost()
                        .label("重新检测").disabled(self.engine.busy.is_some())
                        .on_click(cx.listener(|s, _, _, cx| s.check_engine(cx)))))
            });
        form::section_icon(
            (label("browserTitle", "浏览器"), "", Some(IconName::Earth)),
            body,
            cx,
        )
    }

    fn engine_toggle(&self, cx: &Context<Self>) -> Div {
        let toggle = Switch::new("browser-full-engine")
            .accessibility_label(label("browserFullEngine", "启用完整浏览器"))
            .checked(
                self.engine
                    .state
                    .as_ref()
                    .is_some_and(|s| s.full_browser_enabled),
            )
            .disabled(!self.engine.can_switch() || self.engine.busy.is_some())
            .on_click(cx.listener(|s, value, _, cx| s.run_engine(Action::Save(*value), cx)));
        engine_row((label("browserFullEngine", "启用完整浏览器"), label("browserFullEngineDescription", "安装完整内核后，由程序统一切换用户浏览与 Agent 操作。默认关闭，使用更省内存的轻量浏览器。")), toggle, cx)
    }

    fn active_engine(&self, cx: &Context<Self>) -> Div {
        let state = self.engine.state.as_ref();
        let name = match state.map(|s| s.active_engine.as_str()) {
            None if self.engine.busy == Some(Action::Read) => {
                label("browserEngineLoading", "正在读取设置…")
            }
            Some("chromix") => label("browserEngineFull", "完整浏览器 · Chromix"),
            Some("webview") | None => label("browserEngineLight", "轻量浏览器 · WebView"),
            _ => "未知内核",
        };
        let hint = match state {
            Some(s) if s.can_switch == Some(false) => {
                "当前宿主支持检测和修复组件，浏览器标签仍由 WebView 显示。"
            }
            Some(s) if s.pending => label(
                "browserEnginePending",
                "切换已保存。请先完成当前任务并关闭浏览器标签，程序会在安全时切换。",
            ),
            Some(_) => label(
                "browserEngineUnified",
                "用户和 Agent 使用同一内核、同一标签与登录状态。",
            ),
            None => "当前工作台使用系统 WebView 浏览网页。",
        };
        engine_row(
            (label("browserActiveEngine", "当前使用"), hint),
            engine_status(name, cx),
            cx,
        )
    }

    fn install_labels(&self)->(&'static str,&'static str){
        match self.engine.installed {
            Some(true) if !self.engine.can_switch() => (
                "完整内核组件已安装。当前宿主暂不支持切换。",
                label("browserEngineRepair", "检查并修复"),
            ),
            Some(true) => (
                label(
                    "browserEngineInstalled",
                    "已安装。可按需启用，下载完成不会自动改变你的选择。",
                ),
                label("browserEngineRepair", "检查并修复"),
            ),
            Some(false) => (
                label(
                    "browserEngineNotInstalled",
                    "未安装完整内核时，轻量浏览器仍可正常使用。",
                ),
                label("browserEngineInstall", "安装完整内核"),
            ),
            None if self.engine.busy == Some(Action::Read) => (
                label("browserEngineLoading", "正在读取设置…"),
                label("browserEngineInstall", "安装完整内核"),
            ),
            None => (
                "暂时无法确认完整内核的安装状态。",
                label("browserEngineRepair", "检查并修复"),
            ),
        }
    }

    fn install_engine(&self, cx: &Context<Self>) -> Div {
        let installing = self.engine.progress.is_some();
        let (hint,button_text)=self.install_labels();
        let button = Button::new("browser-install-engine")
            .small()
            .outline()
            .rounded_full()
            .h_8()
            .px_3()
            .icon(IconName::Download)
            .loading(installing)
            .label(if installing {
                self.progress_label(cx)
            } else {
                button_text.to_owned()
            })
            .disabled(installing || self.engine.state.is_none() || self.engine.busy.is_some())
            .on_click(cx.listener(|s, _, _, cx| s.install_browser(cx)));
        engine_row(
            (label("browserEngineInstallation", "完整内核"), hint),
            button,
            cx,
        )
    }
}

fn engine_row((title, hint): (&str, &str), control: impl IntoElement, cx: &App) -> Div {
    form::row(title, hint, control, cx)
        .border_t_1()
        .border_color(Colors::get(cx).border.opacity(0.6))
}

fn engine_status(label: &'static str, cx: &App) -> Div {
    div()
        .text_xs()
        .line_height(rems(1.))
        .text_color(Colors::get(cx).muted_fg)
        .child(label)
}

fn label(key: &str, fallback: &'static str) -> &'static str {
    crate::native_language::label("GeneralSettings", &[key]).unwrap_or(fallback)
}
