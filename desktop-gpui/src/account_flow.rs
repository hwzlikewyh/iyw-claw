use super::*;
use std::time::Duration;

impl Login {
    pub(super) fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.closing(cx) || self.challenge.is_some() {
            return;
        }
        let identifier = self.identity.read(cx).value().trim().to_owned();
        let password = self.password.read(cx).value();
        let code = self.code.read(cx).value();
        let action = match self.mode {
            Mode::Password => "password",
            Mode::Phone => "phone",
            Mode::Register => "register",
            Mode::Reset => "reset_password",
            Mode::Binding => "bind_phone",
            Mode::Steps => {
                self.continue_step(w, cx);
                return;
            }
            _ => return,
        };
        if identifier.is_empty()
            || (matches!(self.mode, Mode::Password | Mode::Register | Mode::Reset)
                && password.is_empty())
        {
            self.error = "请填写账号和必填信息".into();
            cx.notify();
            return;
        }
        if self.mode != Mode::Password
            && (self.captcha_key.is_none()
                || code.len() != 6
                || !code.bytes().all(|b| b.is_ascii_digit()))
        {
            self.error = "请先获取并输入六位验证码".into();
            cx.notify();
            return;
        }
        let data = json!({"username":if self.mode==Mode::Password{identifier.as_str()}else{""},
            "phone":if self.mode!=Mode::Password{identifier.as_str()}else{""},"password":password.as_ref(),
            "captcha":code.as_ref(),"captchaKey":self.captcha_key,"flowId":self.flow["flow_id"]});
        self.request(action, data, w, cx);
    }

    pub(super) fn send_code(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.remaining() > 0 {
            return;
        }
        let phone = self.identity.read(cx).value();
        if phone.len() != 11
            || !phone.starts_with('1')
            || !phone.bytes().all(|ch| ch.is_ascii_digit())
        {
            self.error = "请输入正确的手机号".into();
            cx.notify();
            return;
        }
        let action = if self.challenge.is_some() {
            "image_captcha_refresh"
        } else {
            "phone_captcha"
        };
        let payload = json!({"phone":phone.as_ref(),"type":self.sms_kind(),"challengeId":self.challenge.as_ref().map(|c|&c.id)});
        self.request(action, payload, w, cx);
    }
    fn sms_kind(&self) -> i32 {
        match self.mode {
            Mode::Reset => 3,
            Mode::Register => 4,
            _ => 1,
        }
    }
    pub(super) fn verify(&mut self, position: u32, w: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = &self.challenge else { return };
        if position == 0
            || position as f32 > crate::account_puzzle::MAX_POSITION
            || self.busy
            || self.closing(cx)
        {
            return;
        }
        let phone = self.identity.read(cx).value();
        self.request("image_captcha_verify",json!({"phone":phone.as_ref(),"type":self.sms_kind(),"challengeId":c.id,"coordsX":position}),w,cx);
    }
    fn continue_step(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (action, mut data) = match self.flow["status"].as_str() {
            Some("identity_required") => (
                "set_identity",
                json!({"identity":if self.choice=="designer"{1}else{0}}),
            ),
            Some("no_workspace") => ("create_personal", json!({})),
            Some("workspace_required") if !self.choice.is_empty() => {
                ("select_workspace", json!({"orgCode":self.choice}))
            }
            _ => return,
        };
        data["flowId"] = self.flow["flow_id"].clone();
        self.request(action, data, w, cx);
    }
    fn request(
        &mut self,
        action: &'static str,
        data: Value,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error.clear();
        let phone = self.phone_generation;
        let api = self.api.clone();
        cx.spawn_in(w, async move |form, cx| {
            let client = api.clone();
            let result = cx
                .background_executor()
                .spawn(async move { client.auth(action, data) })
                .await;
            let mut unused = result
                .as_ref()
                .ok()
                .and_then(|v| v["image_challenge"]["id"].as_str())
                .map(str::to_owned);
            let _ = form.update_in(cx, |s, w, cx| {
                s.busy = false;
                if s.phone_generation == phone && !s.closing(cx) {
                    match result {
                        Ok(data) => {
                            s.accept(data, w, cx);
                            if s.challenge.as_ref().map(|c| &c.id) == unused.as_ref() {
                                unused = None;
                            }
                        }
                        Err(error) => {
                            if action == "image_captcha_verify" {
                                s.challenge_rejected(w, cx);
                            }
                            s.error = error;
                        }
                    }
                }
                cx.notify();
            });
            if let Some(id) = unused {
                cx.background_executor()
                    .spawn(async move {
                        let _ = api.auth("image_captcha_cancel", json!({"challengeId":id}));
                    })
                    .detach();
            }
        })
        .detach();
        cx.notify();
    }
    pub(super) fn accept(&mut self, data: Value, w: &mut Window, cx: &mut Context<Self>) {
        match data["status"].as_str() {
            Some("authenticated") => {
                match serde_json::from_value::<Profile>(data["profile"].clone()) {
                    Ok(p) if p.logged_in => {
                        self.flow = Value::Null;
                        self.scan = None;
                        self.accept_profile(p, w, cx);
                    }
                    _ => self.error = "登录响应缺少账户资料".into(),
                }
            }
            Some("password_reset") => {
                self.switch(Mode::Password, w, cx);
                self.notice = "密码已重置，请使用新密码登录。".into();
            }
            Some(
                "phone_binding_required"
                | "workspace_required"
                | "identity_required"
                | "no_workspace",
            ) => {
                self.mode = if data["status"] == "phone_binding_required" {
                    Mode::Binding
                } else {
                    Mode::Steps
                };
                self.scan = None;
                self.qr = None;
                self.cooldown = None;
                self.tick.take();
                self.captcha_key = None;
                self.challenge = None;
                self.identity.update(cx, |f, cx| {
                    f.set_placeholder("请输入手机号", w, cx);
                    f.set_value("", w, cx);
                });
                self.code.update(cx, |f, cx| f.set_value("", w, cx));
                self.choice.clear();
                self.flow = data;
                self.password.update(cx, |f, cx| f.set_value("", w, cx));
            }
            Some("captcha") => {
                self.captcha_key = data["captcha_key"].as_str().map(str::to_owned);
                self.challenge = None;
                if !data["image_challenge"].is_null() {
                    self.install_challenge(&data["image_challenge"], w, cx);
                } else if data["security_verification_required"] == true {
                    self.error = "本次短信需要安全验证，请刷新后重试。".into();
                } else if self.captcha_key.is_some() {
                    self.start_cooldown(cx);
                }
            }
            _ => {
                self.error = data["message"]
                    .as_str()
                    .unwrap_or("无法读取登录结果，请重试")
                    .into()
            }
        }
    }
    pub(super) fn remaining(&self) -> u64 {
        self.cooldown
            .map_or(0, |t| 60u64.saturating_sub(t.elapsed().as_secs()))
    }
    fn start_cooldown(&mut self, cx: &mut Context<Self>) {
        self.cooldown = Some(Instant::now());
        self.tick = Some(cx.spawn(async move |view, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if !view
                .update(cx, |s, cx| {
                    cx.notify();
                    s.remaining() > 0
                })
                .unwrap_or(false)
            {
                break;
            }
        }));
    }
}
