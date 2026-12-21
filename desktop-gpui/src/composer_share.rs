use crate::{motion::DialogLayout, workspace::Workspace, workspace_settings::WindowPicker};
use gpui_kit::*;
use serde_json::{json, Value};
use std::rc::Rc;

impl Workspace {
    pub(crate) fn refresh_sharing_available(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |api| {
                let served: Value = api.call("computer_available", json!({}))?;
                if served["available"] != true {
                    return Ok(false);
                }
                let settings: Value = api.call("get_computer_tools_settings", json!({}))?;
                Ok(settings["enabled"] == true)
            },
            |s, r, _| s.delivery.share_available = r.unwrap_or(false),
        );
    }
    pub(crate) fn open_share_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else {
            return;
        };
        let picker = cx.new(|cx| WindowPicker::new(api, cx));
        let guard = picker.downgrade();
        let modal = self.open_native_dialog(
            (
                DialogLayout::WindowPicker,
                WindowPicker::title(),
                Rc::new(move |_, _| picker.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|p| !p.read(cx).changing())),
            ),
            w,
            cx,
        );
        let focus = self.draft.read(cx).focus_handle(cx);
        modal.update(cx, |m, _| m.return_focus_to(focus));
    }
}
