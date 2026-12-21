use super::*;
use super::actions::Change;
use crate::dialog_controls::Metrics;

struct Confirm {
    market: WeakEntity<Market>,
    modal: Option<WeakEntity<NativeDialog>>,
    change: Change,
    submitted: bool,
}

impl Market {
    pub(super) fn confirm_inventory(&self, change: Change, w: &mut Window, cx: &mut Context<Self>) {
        if self.refreshing() || self.reference.busy() { return; }
        let Some(owner) = self.owner.upgrade() else { return };
        let market = cx.weak_entity();
        let observer = cx.entity();
        let guard = market.clone();
        let form = cx.new(|_| Confirm { market, modal: None, change, submitted: false });
        let body = form.clone();
        let modal = owner.update(cx, |s, cx| s.open_native_dialog((
            DialogLayout::Standard, "确认操作",
            Rc::new(move |_, _| body.clone().into_any_element()),
            Rc::new(move |cx| guard.upgrade().is_none_or(|s| !s.read(cx).inventory_busy())),
        ), w, cx));
        form.update(cx, |s, cx| {
            s.modal = Some(modal.downgrade());
            cx.observe_in(&observer, w, |s, market, w, cx| {
                let market = market.read(cx);
                if s.submitted && !market.inventory_busy() {
                    s.submitted = false;
                    if market.inventory.as_ref().is_none_or(|inv| inv.error.is_none()) { s.close(w, cx); }
                }
                cx.notify();
            }).detach();
        });
    }
}

impl Confirm {
    fn close(&self, w: &mut Window, cx: &mut App) {
        if let Some(modal) = &self.modal { NativeDialog::dismiss(modal, w, cx); }
    }
    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.submitted { return; }
        let Ok(started) = self.market.update(cx, |s, cx| {
            if s.refreshing() { return false; }
            match &self.change {
                Change::Remove(id) => s.remove_connector(id.clone(), cx),
                change => s.change_skill(change.clone(), cx),
            }
            s.inventory_busy()
        }) else { return };
        self.submitted = started;
        cx.notify();
    }
}

impl Render for Confirm {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(market) = self.market.upgrade() else { return div() };
        let m = market.read(cx);
        let busy = m.inventory_busy();
        let error = m.inventory.as_ref().and_then(|inv| inv.error.as_ref());
        let remove = matches!(self.change, Change::Remove(_));
        let (label, hint) = if remove {
            ("卸载", "卸载这个连接器？已有对话的选择会保留，并提示重新安装。")
        } else {
            ("纳入管理", "将此副本作为 iyw 托管源？Agent 中已有副本会保留为冲突备份。")
        };
        let c = Colors::get(cx);
        let danger = c.danger();
        let metrics = Metrics::new(1., cx);
        let cancel = metrics.button("cancel-local-change", "取消", false).disabled(busy)
            .on_click(cx.listener(|s, _, w, cx| s.close(w, cx)));
        let confirm = metrics.button("confirm-local-change", label, !remove)
            .when(remove, |b| b.text_color(danger).bg(danger.opacity(0.1)).border_color(transparent_black())
                .hover(move |v| v.bg(danger.opacity(0.2))))
            .disabled(busy).on_click(cx.listener(|s, _, _, cx| s.submit(cx)));
        v_flex().relative().p_6().gap_6().text_sm()
            .child(v_flex().gap_1p5().child(div().pr_10().text_lg().font_weight(FontWeight::MEDIUM).child(label))
                .child(div().text_color(c.muted_fg).child(hint)))
            .child(Button::new("close-local-change").absolute().top_4().right_4().ghost().size_8().rounded_full()
                .icon(crate::sidebar_controls::icon(include_bytes!("../assets/dialog/X.svg"),16.))
                .tooltip("关闭").accessibility_label("关闭确认").disabled(busy)
                .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))))
            .when_some(error, |v, e| v.child(div().text_color(danger).child(e.clone())))
            .child(metrics.footer(w).child(cancel).child(confirm))
    }
}
