use super::*;
use crate::sidebar_controls::icon;

impl Detail {
    pub(super) fn connector_view(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        self.init_connection(w, cx);
        let c = Colors::get(cx);
        let completed = self.connection.task.as_ref().is_some_and(|t| t.phase == "completed");
        let form = !self.form_busy() && (self.connection.editing || !self.installed || !completed);
        let text = self.data.as_ref().and_then(|v| v["description"].as_str())
            .filter(|s| !s.is_empty()).unwrap_or(&self.item.summary);
        let heading = v_flex().px_6().pt_6().pb_4().gap_1p5().flex_shrink_0()
            .child(div().pr_10().text_lg().font_weight(FontWeight::MEDIUM).child(self.item.name.clone()))
            .child(div().text_sm().text_color(c.muted_fg).line_clamp(5).overflow_hidden().child(text.to_owned()));
        let content = v_flex().gap_4().min_w_0().px_6().pb_4().text_sm()
            .child(div().text_xs().text_color(c.muted_fg)
                .child("添加会保存配置或下载组件。需要登录的连接器请继续完成授权与连接检查。完成后可按对话开启。"))
            .children(self.task_status(cx))
            .when(self.loading, |v| v.child("正在加载详情…"))
            .when_some(self.market.upgrade().and_then(|m| m.read(cx).installs.error.clone()), |v, error| {
                v.child(div().text_xs().text_color(c.danger()).child(error))
                    .child(Button::new("retry-install-state").small().outline().rounded_full().label("刷新安装状态")
                        .on_click(cx.listener(|s, _, _, cx| { let _ = s.market.update(cx, |m,cx| m.poll_installs(cx)); })))
            })
            .when(self.data.is_some() && self.options().is_empty(), |v| v.child(div().text_color(c.danger()).child("此连接器不适用于当前系统")))
            .children(self.option_details(form, cx))
            .when(form, |v| v.children(self.parameter_fields(cx)))
            .when_some(self.connection.error.as_ref().or(self.error.as_ref()), |v, e| {
                v.child(div().text_color(c.danger()).child(e.clone()))
            })
            .when(self.data.is_none() && self.error.is_some(), |v| v.child(
                Button::new("retry-connector").outline().rounded_full().h_9().label("重试")
                    .on_click(cx.listener(|s, _, _, cx| s.retry(cx)))));
        v_flex().relative().track_focus(&self.focus).w_full().min_h_0()
            .max_h(w.viewport_size().height * 0.85)
            .child(heading)
            .child(div().id("connector-fields").min_h_0().overflow_y_scroll().child(content))
            .child(self.connector_actions(form, w, cx))
            .child(Button::new("close-connector-detail").absolute().top_4().right_4().size_8()
                .ghost().rounded_full().icon(icon(include_bytes!("../assets/dialog/X.svg"),16.))
                .accessibility_label("关闭详情").tooltip("关闭")
                .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))))
    }

    fn option_details(&self, form: bool, cx: &Context<Self>) -> Option<Div> {
        let option = self.option()?;
        let install = &option["spec"]["iyw_install"];
        let runtime = if option["protocol"] == "stdio" { "本机 / 当前服务端" } else { "远程服务" };
        let auth = match install["auth_mode"].as_str() {
            Some("env" | "header") => "由你填写访问凭据",
            Some("oauth") => "通过浏览器登录",
            Some("cli") => "CLI 登录",
            _ => "无需账号",
        };
        let c = Colors::get(cx);
        let info = v_flex().gap_1().rounded(px(8.)).bg(c.muted).p_3()
            .child(format!("运行位置：{runtime}")).child(format!("认证方式：{auth}"))
            .when(install["artifact"] == true, |v| v.child(div().text_xs().text_color(c.muted_fg)
                .child("此选项会下载文件到受管目录。执行需要相应运行环境。")));
        Some(v_flex().gap_4().flex_shrink_0()
            .when_some(option["description"].as_str().filter(|s| form && !s.is_empty()), |v, desc| {
                v.child(div().text_xs().text_color(c.muted_fg).child(desc.to_owned()))
            })
            .child(info)
            .when(form, |v| v.child(v_flex().gap_2().child("接入方式").child(self.connection_picker(cx)))))
    }

    fn task_status(&self, cx: &Context<Self>) -> Option<Div> {
        let task = self.connection.task.as_ref()?;
        let c = Colors::get(cx);
        Some(v_flex().gap_2().rounded(px(8.)).border_1().border_color(c.border).p_3()
            .child(div().font_weight(FontWeight::MEDIUM).child(task.label()))
            .when_some(task.error.as_ref(), |v, e| v.child(div().text_xs().text_color(c.danger())
                .child(crate::request_error::sanitize(e))))
            .when(task.active(), |v| v.child(div().text_xs().text_color(c.muted_fg)
                .child("可以关闭此面板，稍后回来查看进度。替换配置提交前会保留现有连接器。")))
            .when(task.active() && task.cancellable, |v| v.child(
                Button::new("cancel-connector-install").small().outline().rounded_full().label("取消安装")
                    .disabled(task.phase=="cancelling" || self.connection.submitting)
                    .on_click(cx.listener(|s, _, w, cx| s.submit_connector(true, w, cx))))))
    }

    fn connector_actions(&self, form: bool, w: &Window, cx: &Context<Self>) -> Div {
        let busy = self.form_busy();
        let installed = self.installed;
        let completed = self.connection.task.as_ref().is_some_and(|t| t.phase == "completed");
        let login = self.option().is_some_and(|v| matches!(v["spec"]["iyw_install"]["auth_mode"].as_str(), Some("oauth" | "cli")));
        let label = if self.connection.task.is_some() && !completed { "重试" }
            else if login { "添加并登录" } else { "添加到我的连接器" };
        let secondary = |id: &'static str, label: &'static str| Button::new(id).outline().h_9().px_3().rounded_full().label(label);
        crate::dialog_controls::Metrics::new(1., cx).footer(w).flex_wrap().flex_shrink_0()
            .border_t_1().border_color(Colors::get(cx).border).py_4().px_6()
            .child(secondary("close-installation", if busy { "后台继续" } else { "关闭" })
                .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))))
            .when(installed, |v| v.child(secondary("use-connected", "用于当前对话")
                .on_click(cx.listener(|s, _, w, cx| s.proceed(true, w, cx)))))
            .when(installed && !form && !busy, |v| v.child(secondary("reconfigure", "重新配置")
                .on_click(cx.listener(|s, _, _, cx| { s.connection.editing = true; cx.notify(); }))))
            .when(installed && !busy, |v| v.child(Button::new("manage-connector").primary().h_9()
                .px_3().rounded_full().label("管理已安装连接器")
                .on_click(cx.listener(|s, _, w, cx| s.proceed(false, w, cx)))))
            .when(form, |v| v.child(Button::new("add-connector").primary().h_9().px_3().rounded_full()
                .disabled(busy || self.option().is_none() ||
                    self.market.upgrade().is_none_or(|m| m.read(cx).installs.error.is_some())).label(label)
                .on_click(cx.listener(|s, _, w, cx| s.submit_connector(false, w, cx)))))
    }
}
