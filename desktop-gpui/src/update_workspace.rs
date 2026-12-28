use super::*;

impl UpdateCheck {
    pub(crate) fn badge(&self) -> Option<&str> {
        match self.status {
            Phase::Idle | Phase::Checking | Phase::Launched | Phase::Failed => None,
            _ => self.available(),
        }
    }
}

impl Workspace {
    pub(crate) fn init_update_check(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        let api = self.api.clone();
        let panel = cx.new(|cx| {
            let mut s = UpdateCheck {
                api,
                owner: Some(owner),
                scale: Rc::new(Cell::new(1.)),
                ..Default::default()
            };
            s.start(w, cx);
            s
        });
        let mut last = (None, false);
        cx.observe(&panel, move |_, view, cx| {
            let view = view.read(cx);
            let current = (view.badge().map(str::to_owned), view.checking());
            if last != current {
                last = current;
                cx.notify();
            }
        })
        .detach();
        self.update_check = Some(panel);
    }

    pub fn check_update_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count > 0 {
            return;
        }
        let Some(panel) = self.update_check.clone() else {
            return;
        };
        let layout = panel.read(cx).layout();
        let title = if matches!(layout, DialogLayout::UpdateRequired) {
            message("requiredUpdate")
        } else {
            message("versionTitle")
        };
        let body = panel.clone();
        let guard = panel.downgrade();
        let modal = self.open_native_dialog(
            (
                layout,
                title,
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(move |cx| {
                    guard
                        .upgrade()
                        .is_none_or(|panel| panel.read(cx).closable(cx))
                }),
            ),
            w,
            cx,
        );
        panel.update(cx, |s, cx| s.opened(modal, cx));
    }
}
