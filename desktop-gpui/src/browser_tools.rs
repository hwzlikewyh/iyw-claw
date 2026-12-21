use super::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme, Icon, Sizable};
use gpui_kit::prelude::FluentBuilder;
use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

#[path = "browser_delivery.rs"]
mod delivery;
#[path = "browser_tools_menu.rs"]
mod menu;
#[path = "browser_picker.rs"]
mod picker;
#[path = "browser_menu_backdrop.rs"]
mod backdrop;

const SESSION_CHANGED: &str = "目标对话已切换，请在当前对话重新添加。";
const TAB_CHANGED: &str = "网页已切换，请在当前页重试。";

#[derive(Deserialize)]
pub(super) struct Reply {
    serial: u64,
    data: Option<Value>,
    error: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Share,
    Send,
    Edit,
    Select,
    Hold,
    Hover,
    Pick,
}

#[derive(Clone, PartialEq)]
struct Target {
    tab: String,
    generation: u64,
    url: String,
    session: u64,
    topic: Option<i32>,
}

struct Pending {
    target: Target,
    action: Action,
    serial: u64,
}

#[derive(Default)]
pub(super) struct Tools {
    backdrop: backdrop::Backdrop,
    menu: bool,
    downloads: bool,
    serial: u64,
    pending: Option<Pending>,
    picker: Option<picker::Picker>,
    message: Option<(String, bool)>,
    timer: Option<Task<()>>,
}

impl Tools {
    pub(super) fn covering(&self) -> bool {
        self.menu || self.downloads || self.picker.is_some()
    }

    pub(super) fn dismiss(&mut self, cx: &mut App) {
        self.backdrop.clear(cx);
        self.menu = false;
        self.downloads = false;
        if let Some(picker) = self.picker.take() {
            picker.release(cx);
        }
        self.pending = None;
        self.message = None;
        self.timer = None;
    }
}

impl Browser {
    fn tool_target(&self, cx: &App) -> Option<Target> {
        let tab = self.current()?;
        let owner = self.owner.upgrade()?;
        let workspace = owner.read(cx);
        Some(Target {
            tab: tab.id.clone(),
            generation: tab.generation,
            url: tab.url.clone(),
            session: workspace.epoch,
            topic: workspace.displayed_topic(),
        })
    }

    pub(super) fn tool_notice(&mut self, text: &str, failed: bool, cx: &mut Context<Self>) {
        self.tools.message = Some((text.into(), failed));
        self.tools.timer = Some(cx.spawn(async move |browser, cx| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = browser.update(cx, |s, cx| {
                s.tools.message = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn perform(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        self.tools.menu = false;
        self.restore_page(cx);
        let Some(target) = self.tool_target(cx) else {
            return;
        };
        match action {
            Action::Share => self.deliver_link(target, w, cx),
            Action::Hold => self.run_tool(
                target,
                action,
                json!({"kind":"hold","held":!self.state.held}),
            ),
            Action::Select | Action::Edit | Action::Send => {
                self.run_tool(target, action, json!({"kind":"capture"}))
            }
            _ => return,
        }
        cx.notify();
    }

    fn run_tool(&mut self, target: Target, action: Action, spec: Value) {
        if self.tools.pending.is_some() {
            return;
        }
        self.tools.serial = self.tools.serial.wrapping_add(1);
        let serial = self.tools.serial;
        self.send(json!({"action":"page_tool","tab":target.tab,"serial":serial,"tool":spec}));
        self.tools.pending = Some(Pending {
            target,
            action,
            serial,
        });
    }

    pub(super) fn update_tools(
        &mut self,
        reply: Option<Reply>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tools.pending.is_none() && self.tools.picker.is_none() {
            return;
        }
        let active = self.tool_target(cx);
        let current = self
            .tools
            .pending
            .as_ref()
            .map(|p| &p.target)
            .or_else(|| self.tools.picker.as_ref().map(|p| &p.target));
        if current != active.as_ref() || !self.visible || self.state.prompt.is_some() {
            self.tools.dismiss(cx);
            self.restore_page(cx);
            self.tool_notice(TAB_CHANGED, true, cx);
            return;
        }
        let Some(reply) = reply else { return };
        let Some(pending) = self.tools.pending.as_ref() else {
            return;
        };
        if pending.serial != reply.serial {
            return;
        }
        let Pending { target, action, .. } = self.tools.pending.take().unwrap();
        if matches!(action, Action::Hover | Action::Pick) {
            self.inspect_result((action, reply.data), w, cx);
        } else if reply.error.is_some() {
            self.tool_notice("网页操作失败，请稍后重试。", true, cx);
        } else if action != Action::Hold {
            self.prepare_shot((target, action, reply.data), w, cx);
        }
        cx.notify();
    }

    pub(crate) fn downloads_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.tools.downloads = open;
        self.restore_page(cx);
    }

    fn restore_page(&mut self, cx: &mut Context<Self>) {
        self.update_backdrop(cx);
        if !self.state.full && !self.menu_capture_pending() {
            let show = self
                .owner
                .upgrade()
                .is_some_and(|ws| ws.read(cx).dialog_count == 0);
            self.show_active(show, cx);
        }
        cx.notify();
    }

    pub(super) fn tool_feedback(&self, cx: &Context<Self>) -> Option<Div> {
        let (message, failed) = match (self.state.reason.as_ref(), self.tools.message.as_ref()) {
            (_, Some((message, failed))) => (message, *failed),
            (Some(reason), None) => (reason, false),
            _ => return None,
        };
        let theme = cx.theme();
        Some(
            div()
                .flex_shrink_0()
                .px_3()
                .py_2()
                .text_xs()
                .bg(theme.muted.opacity(0.4))
                .text_color(if failed {
                    theme.danger
                } else {
                    theme.muted_foreground
                })
                .child(
                    div()
                        .id("browser-info")
                        .role(Role::Status)
                        .max_h(px(80.))
                        .overflow_y_scroll()
                        .child(message.clone()),
                ),
        )
    }
}
