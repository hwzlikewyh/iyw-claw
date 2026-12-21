use crate::{
    scenario_card::{self, WelcomeSize},
    workspace::Workspace,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    h_flex, v_flex, ActiveTheme,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{json, Value};

#[path = "builtin_scenarios.rs"]
pub(crate) mod builtin;

#[derive(Default)]
pub struct Home {
    pub transition: Option<crate::motion::SidebarTransition>,
    pub(super) viewport: Option<Size<Pixels>>,
    pub independent: bool,
    pub collapsed: bool,
    pub(crate) drawer: Option<crate::sidebar::Drawer>,
    pub sidebar_width: f32,
    pub(crate) auxiliary_width: Option<f32>,
    pub resizing: bool,
    pub resize_grab_offset: std::rc::Rc<std::cell::Cell<f32>>,
    pub folded: bool,
    pub(crate) automation_badge: u64,
    pub(crate) automation_request: u64,
    pub category: String,
    pub scenarios: Option<Result<std::rc::Rc<Value>, String>>,
    pub scenario_images: std::collections::HashMap<String, Option<std::sync::Arc<Image>>>,
    pub account: crate::account_sidebar::AccountState,
}

impl Workspace {
    pub fn load_home(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |api| api.call::<Value>("scenarios_catalog", json!({})),
            |this, result, cx| {
                let mut catalog = match result {
                    Ok(value) => value,
                    Err(error) => {
                        this.home.scenarios = Some(Err(error));
                        this.home.scenario_images.clear();
                        return;
                    }
                };
                if let Some(entries) = catalog["scenarios"].as_array_mut() {
                    entries.sort_by_key(|entry| entry["sortOrder"].as_i64().unwrap_or_default());
                }
                let categories = catalog["categories"].as_array().into_iter().flatten();
                let entries = catalog["scenarios"].as_array().into_iter().flatten();
                let active = categories.clone().find(|c| c["key"] == this.home.category)
                    .or_else(|| categories.clone().find(|c| entries.clone().any(|e|e["categoryKey"]==c["key"])))
                    .or_else(|| categories.into_iter().next());
                if let Some(category)=active {
                    this.home.category=category["key"].as_str().unwrap_or_default().into();
                }
                this.home.scenario_images.retain(|url,_|entries.clone().any(|item|item["icon"]==*url));
                this.home.scenarios=Some(Ok(std::rc::Rc::new(catalog)));
                this.load_scenario_images(cx);
            },
        );
    }

    pub fn welcome(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = self.home.viewport.unwrap_or_else(|| window.viewport_size());
        let padding = (f32::from(viewport.width) * 0.02).clamp(6., 16.);
        let size = WelcomeSize {
            width: f32::from(viewport.width) - padding * 2.,
            height: f32::from(viewport.height) - padding * 2.,
        };
        let editor = v_flex().w_full()
            .child(h_flex().w_full().justify_center().child(self.composer_activity.clone()))
            .child(self.composer_panel(true, window, cx))
            .child(self.conversation_context(window, cx));
        let content = v_flex()
            .w_full()
            .max_w(px(1029.))
            .max_h(px(size.height.max(0.)))
            .gap(px(size.vh(2., 6., 24.)))
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_center()
                    .line_height(relative(1.15))
                    .text_size(px(size.heading()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("原助理，你的")
                    .child(div().text_color(rgb(0x2162ff)).child("工作搭子")),
            )
            // 分屏或草稿增高时只滚动场景，保留输入框和发送工具栏。
            .child(
                div()
                    .id(SharedString::from(format!("welcome-scenarios:{}", self.home.category)))
                    .w_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.scenarios(size, window, cx)),
            )
            .child(self.chat_status_view(cx))
            .when_some(self.controls.error.clone(), |view, error| {
                view.child(
                    div()
                        .text_xs()
                        .text_color(crate::appearance::Colors::get(cx).danger())
                        .child(error),
                )
            })
            .child(
                v_flex()
                    .flex_shrink_0()
                    .gap(px(size.vh(1., 4., 8.)))
                    .child(self.agent_picker(cx))
                    .child(editor),
            );
        let owner = cx.weak_entity();
        div()
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(bounds) = bounds.first() else { return };
                let viewport = bounds.size;
                if owner
                    .upgrade()
                    .is_some_and(|v| v.read(cx).home.viewport != Some(viewport))
                {
                    let owner = owner.clone();
                    window.defer(cx, move |_, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.home.viewport = Some(viewport);
                            cx.notify();
                        });
                    });
                }
            })
            .size_full()
            .child(
                div()
                    .id("welcome-viewport")
                    .size_full()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .min_h_full()
                            .w_full()
                            .p(px(padding))
                            .justify_center()
                            .items_center()
                            .child(content),
                    ),
            )
    }

    fn scenarios(
        &self,
        size: WelcomeSize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let catalog = match &self.home.scenarios {
            None => return scenario_card::loading(window, cx),
            Some(Err(_)) => {
                return self.scenario_notice("官方场景暂时不可用，请直接输入任务。", cx)
            }
            Some(Ok(catalog)) => catalog,
        };
        let mut categories = h_flex()
            .flex_wrap()
            .justify_center()
            .gap(px(size.vh(1., 4., 8.)));
        let Some(items) = catalog["categories"].as_array().filter(|v| !v.is_empty()) else {
            return self.scenario_notice("暂无可用场景，请直接输入任务。", cx);
        };
        for (index, category) in items.iter().enumerate() {
            let key = category["key"].as_str().unwrap_or_default().to_string();
            let button = Button::new(("scenario-category", index))
                .flex_shrink_0()
                .text_size(px(size.vh(2., 12., 14.)))
                .px(px((size.width * 0.015).clamp(6., 12.)))
                .gap(px(size.vh(1., 4., 8.)))
                .h(px(size.vh(5., 28., 36.)))
                .when(
                    category["icon"].as_str().is_some_and(|s| !s.is_empty()),
                    |b| b.icon(scenario_card::scenario_icon(&category["icon"])),
                )
                .label(
                    category["displayName"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                );
            categories = categories.child(
                (if self.home.category == key {
                    button
                        .primary()
                        .bg(crate::appearance::Colors::get(cx).primary)
                        .text_color(white())
                } else {
                    button.outline()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.home.category = key.clone();
                    this.load_scenario_images(cx);
                    cx.notify();
                })),
            );
        }
        let mut cards = div()
            .grid()
            .grid_cols(size.columns())
            .gap(px(size.vh(2., 6., 16.)));
        let mut entries = catalog["scenarios"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter(|(_, item)| item["categoryKey"] == self.home.category)
            .peekable();
        if entries.peek().is_none() {
            cards = cards.child(self.scenario_notice("当前分类暂无可用场景，请切换分类。", cx));
        }
        for (index, item) in entries {
            let catalog = catalog.clone();
            cards = cards.child(
                scenario_card::card((item, self.scenario_image(item)), size, window, cx)
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.apply_scenario(&catalog["scenarios"][index], w, cx)
                    })),
            );
        }
        v_flex()
            .gap(px(size.vh(1.6, 4., 12.)))
            .child(categories)
            .child(cards)
            .into_any_element()
    }

    fn scenario_notice(&self, text: &'static str, cx: &App) -> AnyElement {
        div()
            .w_full()
            .border_1()
            .border_dashed()
            .rounded_lg()
            .border_color(cx.theme().border)
            .py_4()
            .text_center()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }

    fn apply_scenario(&mut self, item: &Value, w: &mut Window, cx: &mut Context<Self>) {
        match crate::scenario_content::content(item, &self.agent) {
            Ok(content) => {
                self.page_request.take();
                self.page_view.take();
                self.set_draft_content(content, w, cx);
                self.draft.update(cx, |input, cx| input.focus(w, cx));
                self.status.clear();
            }
            Err(error) => self.status = format!("场景模板无法载入：{error}"),
        }
        cx.notify();
    }
}
