use crate::{appearance::Colors, workspace::Workspace};
use gpui_kit::{
    component::{v_flex, ActiveTheme},
    prelude::FluentBuilder,
    *,
};

impl Workspace {
    pub(crate) fn composer_panel(
        &self,
        welcome: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let focused = self.draft.read(cx).focus_handle(cx).is_focused(w);
        let c = Colors::get(cx);
        let (border, halo) = if self.draw_activity_border {
            (c.primary.opacity(0.3), c.primary.opacity(0.2))
        } else {
            (cx.theme().ring.opacity(0.65), cx.theme().ring.opacity(0.3))
        };
        let min_height = self.composer_min_height(welcome, w);
        let mut panel = v_flex()
            .relative()
            .w_full()
            .min_w_0()
            .min_h(px(min_height))
            .bg(c.background)
            .border_1()
            .rounded(if welcome {
                px(16.)
            } else {
                w.rem_size() * 0.875
            })
            .border_color(if focused {
                border
            } else {
                cx.theme().input
            })
            .when(focused, |p| {
                p.shadow(vec![
                    BoxShadow::new(px(0.), px(0.), halo).spread_radius(px(1.))
                ])
            });
        if self.draw_activity_border {
            panel = panel.child(w.use_keyed_state("composer-activity", cx, |w, cx| {
                crate::activity_border::ActivityBorder::new(w, cx)
            }));
        }
        if self.picking_agent && !welcome {
            panel = panel.child(self.agent_picker(cx));
        }
        panel
            .child(self.composer_sources(cx))
            .children(self.task_rail(w,cx))
            .child(self.composer_field(welcome, w, cx))
            .child(self.account_points_notice(cx))
            .child(self.composer_toolbar(w, cx))
    }
    fn account_points_notice(&self, cx: &App) -> Div {
        let profile = &self.home.account.profile;
        let label = if profile.workspace_pending {
            "请先完成账户工作空间选择"
        } else if profile.balance_points == Some(0.) && !profile.points_stale {
            "可用点数不足，请补充点数或联系空间管理员"
        } else {
            return div();
        };
        div().child(
            div().id("account-points-notice").role(Role::Status)
                .px_3().pb_2().text_xs().text_color(Colors::get(cx).danger()).child(label),
        )
    }
    fn composer_min_height(&self, welcome: bool, w: &Window) -> f32 {
        if welcome {
            let viewport = self.home.viewport.unwrap_or_else(|| w.viewport_size());
            (f32::from(viewport.height) * 0.23).clamp(96., 167.)
        } else {
            f32::from(w.rem_size()) * 6.
        }
    }
}
