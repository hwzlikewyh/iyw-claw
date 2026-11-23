use crate::{
    account_data::Profile, motion::DialogLayout, native_dialog::NativeDialog, service::Service,
    workspace::Workspace,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use serde_json::{json, Value};
use std::{cell::Cell, rc::Rc, sync::Arc, time::Instant};

#[path = "account_challenge.rs"]
mod challenge;
#[path = "account_gate.rs"]
mod gate;
pub(crate) use gate::window_controls;
#[path = "account_fields.rs"]
mod fields;
#[path = "account_flow.rs"]
mod flow;
#[path = "account_heading.rs"]
mod heading;
#[path = "account_input.rs"]
mod input;
#[path = "account_profile.rs"]
mod profile;
#[path = "account_qr.rs"]
mod qr;
#[path = "account_steps.rs"]
mod steps;
#[path = "account_view.rs"]
mod view;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Checking,
    CheckFailed,
    Wechat,
    Phone,
    Password,
    Register,
    Reset,
    Binding,
    Steps,
    Profile,
    Logout,
}
struct Login {
    api: Service,
    owner: WeakEntity<Workspace>,
    modal: Option<WeakEntity<NativeDialog>>,
    scale: Rc<Cell<f32>>,
    gate: bool,
    colors: crate::appearance::Colors,
    mode: Mode,
    identity: Entity<InputState>,
    password: Entity<InputState>,
    code: Entity<InputState>,
    busy: bool,
    loading_qr: bool,
    generation: u64,
    phone_generation: u64,
    error: String,
    notice: String,
    scan: Option<String>,
    qr: Option<Arc<RenderImage>>,
    polling: Option<Task<()>>,
    captcha_key: Option<String>,
    cooldown: Option<Instant>,
    tick: Option<Task<()>>,
    flow: Value,
    choice: String,
    profile: Profile,
    challenge: Option<challenge::Challenge>,
}

impl Workspace {
    pub fn open_account(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.account_window(false, w, cx);
    }
    pub fn open_logout(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.account_window_with_mode(false, Some(Mode::Logout), w, cx);
    }
    pub(crate) fn account_window(&mut self, gate: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.account_window_with_mode(gate, None, w, cx);
    }
    fn account_window_with_mode(
        &mut self,
        gate: bool,
        initial: Option<Mode>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(api) = self.api.clone() else { return };
        if gate
            && self
                .native_dialogs
                .iter()
                .any(|d| d.read(cx).is_login_gate())
        {
            return;
        }
        let owner = cx.weak_entity();
        let profile = self.home.account.profile.clone();
        let checked = self.home.account.checked;
        let form = cx.new(|cx| {
            let identity =
                cx.new(|cx| InputState::new(w, cx).placeholder("手机号 / 用户名 / 邮箱"));
            let password = cx.new(|cx| {
                InputState::new(w, cx)
                    .masked(true)
                    .placeholder("请输入密码")
            });
            let code = cx.new(|cx| InputState::new(w, cx));
            for field in [&password, &code, &identity] {
                cx.subscribe_in(
                    field,
                    w,
                    move |s: &mut Login, field, event: &InputEvent, w, cx| match event {
                        InputEvent::PressEnter { .. } => s.submit(w, cx),
                        InputEvent::Change => s.input_changed(field, w, cx),
                        InputEvent::Focus | InputEvent::Blur => cx.notify(),
                    },
                )
                .detach();
            }
            let form = Login {
                api,
                owner,
                modal: None,
                scale: Rc::new(Cell::new(1.)),
                gate,
                colors: crate::appearance::Colors::get(cx),
                mode: if let Some(mode) = initial {
                    mode
                } else if gate && !checked {
                    Mode::Checking
                } else if profile.logged_in {
                    Mode::Profile
                } else {
                    Mode::Wechat
                },
                identity,
                password,
                code,
                busy: false,
                loading_qr: false,
                generation: 0,
                phone_generation: 0,
                error: String::new(),
                notice: String::new(),
                scan: None,
                qr: None,
                polling: None,
                captcha_key: None,
                cooldown: None,
                tick: None,
                flow: Value::Null,
                choice: String::new(),
                profile,
                challenge: None,
            };
            cx.on_release(|s, cx| {
                s.clear_resources(cx);
            })
            .detach();
            form
        });
        let content = form.clone();
        let guard = form.downgrade();
        let dialog = self.open_native_dialog(
            (
                if initial == Some(Mode::Logout) {
                    DialogLayout::Logout
                } else if gate {
                    DialogLayout::LoginGate
                } else {
                    DialogLayout::Account
                },
                if gate {
                    "登录 原助理"
                } else {
                    "iyw 账号"
                },
                Rc::new(move |_, _| content.clone().into_any_element()),
                Rc::new(move |cx| {
                    guard.upgrade().is_some_and(|f| {
                        let f = f.read(cx);
                        !f.busy && (!f.gate || f.profile.logged_in)
                    })
                }),
            ),
            w,
            cx,
        );
        let scale = dialog.read(cx).scale.clone();
        form.update(cx, |s, cx| {
            s.modal = Some(dialog.downgrade());
            s.scale = scale;
            if s.mode == Mode::Checking {
                s.check_session(w, cx);
            } else if s.mode == Mode::Wechat {
                s.load_qr(w, cx);
            }
        });
    }
}
impl Login {
    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal {
            NativeDialog::dismiss(modal, w, cx);
        }
    }
    fn closing(&self, cx: &App) -> bool {
        self.modal
            .as_ref()
            .and_then(|m| m.upgrade())
            .is_none_or(|m| m.read(cx).is_closing())
    }
    fn clear_resources(&mut self, cx: &mut App) {
        self.polling.take();
        self.tick.take();
        self.qr = None;
        let mut cancellations = Vec::new();
        if let Some(token) = self.scan.take() {
            cancellations.push(("cancel", json!({"qrToken":token})));
        }
        if let Some(flow) = self.flow.take()["flow_id"].as_str() {
            cancellations.push(("cancel", json!({"flowId":flow})));
        }
        if let Some(c) = self.challenge.take() {
            cancellations.push(("image_captcha_cancel", json!({"challengeId":c.id})));
        }
        if cancellations.is_empty() {
            return;
        }
        let api = self.api.clone();
        cx.background_executor()
            .spawn(async move {
                for (action, data) in cancellations {
                    let _ = api.auth(action, data);
                }
            })
            .detach();
    }
    fn switch(&mut self, mode: Mode, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.mode == mode {
            return;
        }
        self.generation += 1;
        self.clear_resources(cx);
        self.mode = mode;
        self.captcha_key = None;
        self.cooldown = None;
        self.error.clear();
        self.notice.clear();
        self.choice.clear();
        let hint = if mode == Mode::Password {
            "手机号 / 用户名 / 邮箱"
        } else {
            "请输入手机号"
        };
        self.identity.update(cx, |f, cx| {
            f.set_placeholder(hint, w, cx);
            f.set_value("", w, cx);
        });
        self.password.update(cx, |f, cx| {
            f.set_masked(true, w, cx);
            f.set_placeholder(
                if matches!(mode, Mode::Reset | Mode::Register) {
                    "请输入新密码"
                } else {
                    "请输入密码"
                },
                w,
                cx,
            );
            f.set_value("", w, cx)
        });
        self.code.update(cx, |f, cx| f.set_value("", w, cx));
        if mode == Mode::Wechat {
            self.load_qr(w, cx);
        }
        cx.notify();
    }
    fn accept_profile(&mut self, profile: Profile, w: &mut Window, cx: &mut Context<Self>) {
        self.profile = profile.clone();
        let _ = self.owner.update(cx, |s, cx| {
            s.set_account(profile, cx);
            cx.notify();
        });
        self.close(w, cx);
    }
}
