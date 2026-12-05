use crate::{appearance::Colors, service::Service, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{h_flex, Icon, ElementExt},
    prelude::FluentBuilder,
    *,
};
use serde_json::{json, Value};

pub(crate) struct UiToggle {
    api: Option<Service>,
    owner: WeakEntity<Workspace>,
    enabled: Option<bool>,
    busy: bool,
    error: Option<String>,
    hover_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    hover: bool,
}

impl Workspace {
    pub(crate) fn composer_ui_toggle(
        &self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<UiToggle> {
        let (api, owner) = (self.api.clone(), cx.weak_entity());
        w.use_keyed_state("composer-intelligent-ui", cx, move |w, cx| {
            let mut state = UiToggle {
                api,
                owner,
                enabled: None,
                busy: false,
                error: None,
                hover: false,
                hover_bounds: Default::default(),
            };
            state.refresh(None, cx);
            cx.observe_window_activation(w, |s, w, cx| {
                if w.is_window_active() {
                    s.refresh(None, cx);
                }
            })
            .detach();
            state
        })
    }
}

impl UiToggle {
    fn refresh(&mut self, change: Option<bool>, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(api) = self.api.clone() else {
            return;
        };
        self.busy = true;
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let result: Value = match change {
                        Some(enabled) => api.call(
                            "set_intelligent_ui_settings",
                            json!({"settings":{"enabled":enabled}}),
                        ),
                        None => api.call("get_intelligent_ui_settings", json!({})),
                    }?;
                    result["enabled"]
                        .as_bool()
                        .ok_or("智能 UI 配置格式无效".to_owned())
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(enabled) => {
                        s.enabled = Some(enabled);
                        s.error = None;
                    }
                    Err(error) => {
                        eprintln!("智能 UI 配置读取或保存失败：{error}");
                        s.error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for UiToggle {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let enabled = self.enabled.unwrap_or(false);
        let label = self.label();
        let bounds = self.hover_bounds.clone();
        let button = Button::new("composer-intelligent-ui-toggle")
            .role(Role::Switch)
            .aria_toggled(if enabled {
                gpui_kit::accesskit::Toggled::True
            } else {
                gpui_kit::accesskit::Toggled::False
            })
            .accessibility_label(label)
            .h(rems(1.5))
            .px(rems(0.375))
            .rounded_full()
            .text_xs()
            .disabled(self.busy || (self.enabled.is_none() && self.error.is_none()))
            .text_color(if self.error.is_some() {
                c.danger()
            } else if enabled {
                c.primary
            } else {
                c.muted_fg
            })
            .when(enabled, |b| b.bg(c.primary.opacity(0.1)))
            .hover(move |b| {
                b.bg(if enabled {
                    c.primary.opacity(0.15)
                } else {
                    c.muted
                })
            })
            .child(self.content(cx))
            .on_click(cx.listener(|s, _, _, cx| {
                let change = if s.error.is_some() {
                    None
                } else {
                    Some(!s.enabled.unwrap_or(false))
                };
                s.hover = false;
                s.refresh(change, cx);
            }));
        div().id("intelligent-ui-help-anchor").child(button)
            .on_prepaint(move |rect, _, _| bounds.set(rect))
            .on_hover(cx.listener(|s, over, _, cx| { s.hover = *over; cx.notify(); }))
            .when(self.hover, |v| v.child(self.help(window)))
    }
}

impl UiToggle {
    fn help(&self, window: &Window) -> impl IntoElement {
        let bounds = self.hover_bounds.get();
        let width = px(320.).min(window.viewport_size().width - px(12.));
        let left = (bounds.center().x - width / 2.).max(px(6.)).min(window.viewport_size().width - width - px(6.));
        let pointer = bounds.center().x - left;
        let ink = rgb(0x0a0a0a);
        let arrow = canvas(|_, _, _| (), move |b, _, w, _| {
            let x = b.left() + pointer;
            let mut path = PathBuilder::fill();
            path.move_to(point(x - px(5.), b.top()));
            path.line_to(point(x + px(5.), b.top()));
            path.line_to(point(x, b.bottom()));
            path.close();
            if let Ok(path) = path.build() { w.paint_path(path, ink); }
        }).w_full().h(px(4.));
        let content = gpui_kit::component::v_flex().w(width).child(
            gpui_kit::component::v_flex().w_full().rounded(px(16.)).px_3().py_1p5()
                .text_xs().line_height(px(16.)).bg(ink).text_color(rgb(0xffffff))
                .child(self.label()).child("对本机或服务器的所有会话生效，立即应用；关闭后保留已保存的选择。")
        ).child(arrow);
        deferred(anchored().anchor(Anchor::BottomLeft).position(point(left, bounds.top() - px(3.))).child(content)).with_priority(101)
    }
    fn label(&self) -> String {
        self.error.clone().unwrap_or_else(|| {
            if self.enabled.unwrap_or(false) {
                "关闭 Intelligent UI"
            } else {
                "开启 Intelligent UI"
            }
            .into()
        })
    }
    fn content(&self, cx: &App) -> Div {
        let compact = self
            .owner
            .upgrade()
            .is_some_and(|s| s.read(cx).controls.compact);
        h_flex()
            .gap_1()
            .child(
                Icon::from(if self.busy {
                    IconName::LoaderCircle
                } else {
                    IconName::LayoutDashboard
                })
                .size(rems(0.875)),
            )
            .when(!compact, |row| row.child("智能 UI"))
    }
}
