use super::*;
use crate::appearance::Colors;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarAxis, ScrollbarHandle};

// 焦点环画在控件外。只给键盘导航留出余量，滚轮和拖动仍使用原始偏移。
struct FocusScroll(ScrollHandle);

impl ScrollbarHandle for FocusScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.0.bounds()
    }

    fn offset(&self) -> Point<Pixels> {
        self.0.offset()
    }

    fn content_size(&self) -> Size<Pixels> {
        self.0.content_size()
    }

    fn set_offset(&self, mut offset: Point<Pixels>) {
        const MARGIN: Pixels = px(8.);
        let delta = offset.y - self.0.offset().y;
        let margin = if delta < px(0.) { -MARGIN } else { MARGIN };
        offset.y = (offset.y + margin).clamp(-self.0.max_offset().y, px(0.));
        self.0.set_offset(offset);
    }
}

pub(super) fn scroll_panel(handle: &ScrollHandle, content: Stateful<Div>) -> Div {
    let area = content.min_h_0().overflow_y_scroll().track_scroll(handle);
    let scrollbar = Scrollbar::vertical(handle).viewport_from_layout();
    let panel = v_flex().relative().min_h_0().overflow_hidden()
        .child(area)
        .child(div().absolute().inset_0().child(scrollbar));
    Scrollbar::bind_scroll_parent(panel, Rc::new(FocusScroll(handle.clone())), ScrollbarAxis::Vertical)
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(owner) = self.owner.upgrade() else {
            return div();
        };
        let s = owner.read(cx);
        let body = v_flex().gap_3().w_full().text_sm();
        let body = match self.mode {
            Mode::Manage => body.child(self.roster(s, cx)),
            Mode::Memory(topic) => body.child(self.memory(s, topic, cx)),
            Mode::Replay(..) => body.child("将向原收件人重发，并沿用原附件和讨论轮数。")
                .child(Textarea::new(&self.persona).aria_label("编辑并重发").h(rems(9.)).disabled(self.saving)),
            Mode::Invite => body
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child(concat!(
                    "默认由原智能体回复。输入 @ 或点击成员名，可单独向 Bot 提问。",
                    "只有被点名的 Bot 会收到这条消息，之前的对话不会自动分享。"
                )))
                .child(self.text_field(&self.name, "搜索 Bot 名称或智能体", cx))
                .child(self.roster(s, cx)),
            Mode::Profile(id) => body.child(self.profile_fields(s, id, cx)),
            Mode::Group(id) => body.child(self.group_fields(s, id, cx)),
            Mode::Topic(_) => body.child("话题名称").child(self.text_field(&self.name, "话题名称", cx)),
            Mode::Options(..) => body.child(self.option_fields(cx)),
        };
        let over = self.role_too_long(cx);
        let error = self.field_error.as_ref().map(|(_, message)| message)
            .or(self.error.as_ref()).or(s.bots.error.as_ref()).or(s.bots.catalog_error.as_ref());
        v_flex()
            .map(crate::native_dialog::form_navigation)
            .relative().p_6()
            .gap_6().when(self.mode == Mode::Invite, |v| v.gap_3())
            .w_full()
            .min_h_0()
            .max_h(window.viewport_size().height * 0.9)
            .child(div().flex_shrink_0().pr_10().text_lg().font_weight(FontWeight::MEDIUM).child(self.mode.title()))
            .child(self.close_button(cx))
            .child(self.fields_panel(body, window))
            .when_some(error, |v, e| {
                v.child(div().id("bot-form-error").role(Role::Alert).aria_label(e.clone())
                    .text_sm().text_color(Colors::get(cx).danger()).child(e.clone()))
                    .when(matches!(self.mode, Mode::Manage | Mode::Invite), |v| v.child(
                        Button::new("retry-bots").ghost().label("重新加载群聊").disabled(s.bots.loading)
                            .on_click(cx.listener(|f, _, _, cx| {
                                let _ = f.owner.update(cx, |s, cx| {
                                    s.bots.error = None;
                                    s.refresh_bots(cx);
                                    cx.notify();
                                });
                            }))))
            })
            .when(over,|v|v.child(div().text_xs().text_color(Colors::get(cx).danger()).child("角色说明和偏好合计过长，请缩短后保存。")))
            .child(self.actions((s,over),window,cx))
    }
}
impl Form {
    fn fields_panel(&self, body: Div, window: &Window) -> Div {
        let fields = div().id("bot-form-fields").p_1().pr_3().child(body);
        scroll_panel(&self.fields_scroll, fields)
            .m(rems(-0.25)).mr(rems(-0.75))
            .max_h(rems(32.))
            .when(self.mode == Mode::Manage, |v| v.max_h(window.viewport_size().height * 0.55))
    }

    fn close_button(&self,cx:&Context<Self>)->Button {
        Button::new("bot-form-close").absolute().top_4().right_4()
            .ghost().size_8().rounded_full().icon(crate::sidebar_controls::icon(include_bytes!("../assets/dialog/X.svg"),16.))
            .accessibility_label(format!("关闭{}",self.mode.title())).tooltip("关闭")
            .disabled(self.saving)
            .on_click(cx.listener(|form,_,w,cx|form.close(w,cx)))
    }
    fn actions(&self, (s,over):(&Workspace,bool), window:&Window,cx:&Context<Self>)->Div {
        let busy = self.saving || s.bots.saving || s.pending;
        if matches!(self.mode, Mode::Invite | Mode::Manage) {
            return div().w_full().flex_shrink_0().child(self.add_button(busy, cx));
        }
        let close_only = matches!(self.mode, Mode::Memory(_));
        let delete = match self.mode { Mode::Profile(id) => id, _ => None };
        let create = matches!(self.mode, Mode::Group(None) | Mode::Topic(_));
        crate::dialog_controls::Metrics::new(1.,cx).footer(window)
            .flex_shrink_0()
            .when_some(delete, |v, id| v.child(
                Button::new("delete-profile").ghost().rounded_full().h_9().mr_auto()
                    .text_color(Colors::get(cx).danger()).label("删除 Bot").disabled(busy)
                    .on_click(cx.listener(move |f, _, w, cx| f.request_delete(id, w, cx)))))
            .child(
                Button::new("bot-cancel")
                    .outline()
                    .h_9().px_3().rounded_full().text_sm()
                    .label(if close_only { "关闭" } else { "取消" })
                    .disabled(self.saving)
                    .on_click(cx.listener(|f, _, w, cx| f.close(w, cx))),
            )
            .when(!close_only, |row| {
                row.child(
                    Button::new("bot-save")
                        .primary()
                        .h_9().px_3().rounded_full().text_sm()
                        .label(if create { "创建" } else if matches!(self.mode, Mode::Replay(..)) { "重发" } else { "保存" })
                        .loading(self.saving)
                        .disabled(!self.can_save(s, over))
                        .on_click(cx.listener(|f, _, w, cx| f.save(w, cx))),
                )
            })
    }
    pub(super) fn text_field(&self, input: &Entity<InputState>, label: &'static str, cx: &App) -> AnyElement {
        let invalid = self.field_error.as_ref().is_some_and(|(id, _)| *id == input.entity_id());
        Input::new(input).aria_label(label).h_9().rounded_full().px_3()
            .when(invalid, |field| field.border_color(Colors::get(cx).danger()))
            .bg(cx.theme().input.opacity(0.3)).disabled(self.saving).into_any_element()
    }
    fn profile_fields(&self, s: &Workspace, id: Option<i32>, cx: &Context<Self>) -> Div {
        let field=|label:&'static str,input:&Entity<InputState>|v_flex().gap_2()
            .child(div().font_weight(FontWeight::MEDIUM).child(label))
            .child(self.text_field(input, label, cx));
        let muted=cx.theme().muted_foreground;
        let fields = v_flex().gap_4()
            .when(self.extended, |v| v.child(self.avatars(cx)))
            .child(field("Bot 名称",&self.name))
            .child(v_flex().gap_2().child("这个 Bot 的长期偏好")
                .child(Textarea::new(&self.style).aria_label("这个 Bot 的长期偏好").rounded(px(8.)).h(rems(3.625)).disabled(self.saving))
                .child(div().text_xs().text_color(muted).child("随角色保存，适用于使用此 Bot 的所有话题。请勿填写私人信息。")))
            .child(v_flex().gap_2().child("智能体").child(self.agent_tabs(s,cx))
                .child(div().text_xs().text_color(muted).child(if self.agent.is_empty() {"没有可用的智能体"}
                else {"沿用所选智能体的模式和模型设置，实际权限还受下方限制。"})))
            .when(self.extended && !self.agent.is_empty(), |v| v.child(self.default_model(cx)))
            .child(field("描述",&self.detail))
            .child(v_flex().gap_2().child("角色指令")
                .child(Textarea::new(&self.persona).aria_label("角色指令").rounded(px(8.)).h(rems(7.375)).disabled(self.saving)));
        let mut permissions=v_flex().gap_2().p_3().rounded(px(8.)).border_1().border_color(cx.theme().border)
            .child(div().font_weight(FontWeight::MEDIUM).child("Bot 权限上限"));
        for (key, label) in [
            ("hostRead", "读取工作区文件"),
            ("hostWrite", "写入工作区文件"),
            ("terminal", "使用终端"),
            ("mcp", "使用 MCP 工具"),
        ] {
            permissions = permissions.child(
                gpui_kit::component::checkbox::Checkbox::new(key)
                    .label(label)
                    .checked(self.capabilities[key] == true)
                    .disabled(self.saving)
                    .on_click(cx.listener(move |f, on, _, cx| {
                        f.capabilities[key] = json!(*on);
                        cx.notify();
                    })),
            );
        }
        let hint = div().text_xs().text_color(muted)
            .child("这些限制与智能体和平台的权限设置同时生效。终端命令仍使用本机操作系统权限。");
        fields.child(permissions.child(hint)).when(id.is_some(), |v| {
            v.child(
                gpui_kit::component::checkbox::Checkbox::new("bot-enabled")
                    .label("启用")
                    .checked(self.enabled)
                    .disabled(self.saving)
                    .on_click(cx.listener(|f, on, _, cx| {
                        f.enabled = *on;
                        cx.notify();
                    })),
            )
        })
    }
    pub(super) fn pick(
        &self,
        id: (&'static str, usize),
        (label, checked): (&str, bool),
        cx: &Context<Self>,
    ) -> Button {
        Button::new(id)
            .small()
            .ghost()
            .label(if checked { format!("✓ {label}") } else { label.to_owned() })
            .when(checked, |b| b.bg(cx.theme().accent))
            .disabled(self.saving)
    }
}
