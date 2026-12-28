use super::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use std::time::Duration;

impl ModelPicker {
    pub(super) fn empty_models(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let owner = self.owner.upgrade();
        let state = owner
            .as_ref()
            .and_then(|o| o.read(cx).controls.catalogs.get(&self.scope.0));
        let loading = state.is_some_and(|state| state.loading);
        let failed = state.is_some_and(|state| state.error.is_some() && state.models.is_empty());
        let empty = state.is_none_or(|state| state.models.is_empty());
        let retry = empty && !loading && owner.is_some();
        let label = match state {
            Some(_) if loading && empty => "正在加载模型…".to_string(),
            Some(state) if failed => state.error.clone().unwrap_or_default(),
            Some(_) if empty => "当前智能体暂无可用模型。".into(),
            Some(_) => "没有匹配的模型".into(),
            None => "尚未加载模型。".into(),
        };
        h_flex()
            .px_3()
            .py_5()
            .gap_2()
            .min_w_0()
            .text_sm()
            .text_color(c.muted_fg)
            .when(loading && empty, |row| {
                row.child(crate::running_badge::spinner(
                    px(14.),
                    c.muted_fg,
                    Duration::from_secs(1),
                ))
            })
            .child(
                div()
                    .id("model-status")
                    .role(Role::Status)
                    .aria_label(label.clone())
                    .flex_1()
                    .min_w_0()
                    .child(label),
            )
            .when(retry, |row| row.child(self.retry_models(c)))
    }

    fn retry_models(&self, c: Colors) -> Button {
        let retry_owner = self.owner.clone();
        let agent = self.scope.0.clone();
        Button::new("retry-model-catalog")
            .accessibility_label("重新加载模型")
            .flex_shrink_0()
            .h_7()
            .px_2()
            .rounded_md()
            .gap_1()
            .text_xs()
            .text_color(c.primary_text())
            .hover(move |v| v.bg(c.muted))
            .focus_visible(move |v| v.bg(c.muted))
            .child(Icon::from(IconName::RefreshCw).size_3())
            .child("重试")
            .on_click(move |_, _, cx| {
                let _ = retry_owner.update(cx, |s, cx| {
                    s.refresh_routes(cx);
                    s.load_agent_models((agent.clone(), true), cx);
                });
            })
    }
}
