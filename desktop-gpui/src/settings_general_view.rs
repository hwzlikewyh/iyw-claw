use super::*;
use gpui_kit::assets::IconName;

impl Render for General {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .gap_5()
            .child(self.question_settings.clone())
            .child(self.basic(cx))
            .child(self.browser(cx))
            .child(self.delegation_view(cx));
        if !self.message.is_empty() {
            body = body.child(form::status(&self.message, self.failed, cx));
        }
        if self.failed {
            body = body.child(
                Button::new("reload-general")
                    .small()
                    .outline()
                    .label("重试")
                    .disabled(self.loading || self.saving)
                    .on_click(cx.listener(|s, _, w, cx| s.load(w, cx))),
            );
        }
        form::page(
            "native-settings-general",
            (
                "常规",
                "集中管理渲染加速以及多智能体协同等通用偏好。",
                IconName::SlidersHorizontal,
            ),
            body,
            cx,
        )
    }
}
impl General {
    fn basic(&self, cx: &Context<Self>) -> Div {
        let prefs = Preferences::current(cx);
        let skills = Switch::new("skill-auto-update")
            .accessibility_label("自动更新已安装技能")
            .checked(self.auto_update)
            .disabled(self.loading || self.saving || self.delegation.is_null())
            .on_click(cx.listener(|s, value, w, cx| s.save_remote(Some(*value), w, cx)));
        let limit = Input::new(&self.tab_limit).bg(cx.theme().input.opacity(0.3))
            .w(rems(6.))
            .h_9()
            .rounded(px(26.))
            .aria_label("每个窗口的最大标签数");
        let notifications = Switch::new("task-notifications")
            .accessibility_label("任务完成通知")
            .checked(prefs.task_notifications)
            .on_click(cx.listener(|s, value, _, cx| {
                let mut prefs = Preferences::current(cx);
                prefs.task_notifications = *value;
                s.feedback(prefs.save(cx));
                cx.notify();
            }));
        v_flex().gap_5()
            .child(form::section_icon(("技能更新","管理从能力市场安装的技能更新。",Some(IconName::Sparkles)),
                form::row("自动更新已安装技能","自动更新能力市场中的普通技能和专家包；插件包仍需手动更新。",skills,cx),cx))
            .child(form::section_icon(("会话标签","",Some(IconName::PanelsTopLeft)),
                form::row("每个窗口的最大标签数","默认 8 个，设为 0 表示不限制。达到上限后提示先关闭标签；调低上限不会关闭已打开的会话。",limit,cx),cx))
            .child(form::section_icon(("系统通知","当你不在原助理界面时，任务完成后显示系统通知。",Some(IconName::Bell)),
                form::row("任务完成通知","任务完成或后台任务结束时显示系统通知；权限请求和错误通知不受影响。",notifications,cx),cx))
    }
    fn browser(&self, cx: &Context<Self>) -> Div {
        let visible = !crate::display_preferences::Display::browser_hidden(cx);
        let c = Colors::get(cx);
        let toggle = Switch::new("browser-visible")
            .accessibility_label("显示内置浏览器")
            .checked(visible)
            .on_click(cx.listener(|s, value, _, cx| {
                let result = s
                    .owner
                    .update(cx, |owner, cx| owner.set_browser_visibility(*value, cx))
                    .map_err(|_| "工作台已关闭".to_owned())
                    .and_then(|r| r);
                s.feedback(result);
                cx.notify();
            }));
        let body = v_flex()
            .child(form::row(
                "显示内置浏览器",
                "使用系统 WebView 在工作台内浏览网页。",
                toggle,
                cx,
            ))
            .child(
                form::row(
                    "当前使用",
                    "使用系统 WebView 在工作台内浏览网页。",
                    div()
                        .text_xs()
                        .line_height(rems(1.))
                        .text_color(c.muted_fg)
                        .child("轻量浏览器 · WebView"),
                    cx,
                )
                .border_t_1()
                .border_color(c.border.opacity(0.6)),
            )
            .child(
                form::row(
                    "登录与网站数据",
                    "网站登录状态和浏览数据保存在本机的 WebView 配置目录。",
                    div()
                        .text_xs()
                        .line_height(rems(1.))
                        .text_color(c.muted_fg)
                        .child("保留登录状态"),
                    cx,
                )
                .border_t_1()
                .border_color(c.border.opacity(0.6)),
            );
        form::section_icon(("浏览器", "", Some(IconName::Earth)), body, cx)
    }
}
