use super::*;
use crate::{dialog_controls::Metrics, motion::DialogLayout, native_dialog::NativeDialog};
use std::rc::Rc;

struct Migration {
    market: WeakEntity<Market>,
    modal: Option<WeakEntity<NativeDialog>>,
    pending: Option<(Item, Scope, Value)>,
}

impl Market {
    pub(super) fn ask_migration(&self, target: (Item, Scope, Value), w: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.owner.upgrade() else { return };
        let market = cx.weak_entity();
        let form = cx.new(|_| Migration { market, modal: None, pending: Some(target) });
        let body = form.clone();
        let modal = owner.update(cx, |s, cx| s.open_native_dialog((
            DialogLayout::Standard, "迁移连接器到对话管理？",
            Rc::new(move |_, _| body.clone().into_any_element()),
            Rc::new(|_| true),
        ), w, cx));
        form.update(cx, |s, _| s.modal = Some(modal.downgrade()));
    }
}

impl Migration {
    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal { NativeDialog::dismiss(modal, w, cx); }
    }
    fn confirm(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some((item, scope, data)) = self.pending.take() else { return };
        self.close(w, cx);
        let _ = self.market.update(cx, |m, cx| m.apply_reference((item, Some((scope, data))), w, cx));
    }
}
impl Render for Migration {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let metrics = Metrics::new(1., cx);
        let c = Colors::get(cx);
        v_flex().relative().p_6().gap_6().text_sm()
            .child(v_flex().gap_1p5().child(div().pr_10().text_lg().font_weight(FontWeight::MEDIUM)
                .child("迁移连接器到对话管理？"))
                .child(div().text_color(c.muted_fg)
                    .child("这会从各智能体的全局配置中移除该连接器，改为仅在所选对话中启用。其他对话不会继续使用它。")))
            .child(Button::new("close-migration").absolute().right_4().top_4().size_8().ghost().rounded_full()
                .icon(crate::sidebar_controls::icon(include_bytes!("../assets/dialog/X.svg"), 16.))
                .tooltip("关闭").accessibility_label("关闭迁移确认")
                .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))))
            .child(metrics.footer(w)
                .child(metrics.button("cancel-migration", "取消", false)
                    .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))))
                .child(metrics.button("confirm-migration", USE, true)
                    .on_click(cx.listener(|s, _, w, cx| s.confirm(w, cx)))))
    }
}
