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

#[derive(Default)]
pub struct Home {
    pub transition: Option<crate::motion::SidebarTransition>,
    pub(super) viewport: Option<Size<Pixels>>,
    pub independent: bool,
    pub collapsed: bool,
    pub sidebar_width: f32,
    pub resizing: bool,
    pub resize_grab_offset: std::rc::Rc<std::cell::Cell<f32>>,
    pub folded: bool,
    pub groups_folded: bool,
    pub status_filter: Option<String>,
    pub sidebar_scroll: ScrollHandle,
    pub category: String,
    pub scenarios: Option<Result<Value, String>>,
    pub scenario_images: std::collections::HashMap<String, Option<std::sync::Arc<Image>>>,
    pub account: crate::account_sidebar::AccountState,
}

impl Workspace {
    pub fn load_home(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |api| api.call::<Value>("scenarios_catalog", json!({})),
            |this, result, cx| {
                if let Ok(catalog) = &result {
                    let categories = catalog["categories"].as_array().into_iter().flatten();
                    let entries = catalog["scenarios"].as_array();
                    if let Some(category) = categories
                        .clone()
                        .find(|c| {
                            entries.is_some_and(|list| {
                                list.iter().any(|e| e["categoryKey"] == c["key"])
                            })
                        })
                        .or_else(|| categories.into_iter().next())
                    {
                        this.home.category = category["key"].as_str().unwrap_or_default().into();
                    }
                }
                this.home.scenario_images.retain(|url, _| {
                    result.as_ref().is_ok_and(|catalog| {
                        catalog["scenarios"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|item| item["icon"] == *url)
                    })
                });
                this.home.scenarios = Some(result);
                this.load_scenario_images(cx);
            },
        );
    }

    pub fn welcome(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = self.home.viewport.unwrap_or_else(|| window.viewport_size());
        let size = WelcomeSize {
            width: viewport.width.into(),
            height: viewport.height.into(),
        };
        let editor = v_flex()
            .w_full()
            .min_h(px(size.vh(23., 96., 167.)))
            .p(px(size.vh(2., 8., 16.)))
            .gap_2()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(px(16.))
            .child(self.composer_field(true, window, cx))
            .child(
                h_flex()
                    .gap_2()
                    .child(self.quick_message_menu())
                    .child(
                        Button::new("welcome-file")
                            .ghost()
                            .icon(gpui_kit::component::IconName::FolderOpen)
                            .tooltip("文件预览")
                            .on_click(cx.listener(|this, _, w, cx| this.pick_file(w, cx))),
                    )
                    .child(div().flex_1().min_w_0())
                    .child(self.send_control(cx)),
            );
        let content = v_flex()
            .w_full()
            .max_w(px(1029.))
            .gap(px(size.vh(2., 6., 24.)))
            .child(
                h_flex()
                    .justify_center()
                    .text_size(px(size.heading()))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("原助理，你的")
                    .child(div().text_color(rgb(0x2162ff)).child("工作搭子")),
            )
            .child(self.scenarios(size, window, cx))
            .child(self.chat_status_view(cx))
            .child(
                v_flex()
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
                            .p_4()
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
            .filter(|item| item["categoryKey"] == self.home.category)
            .collect::<Vec<_>>();
        entries.sort_by_key(|entry| entry["sortOrder"].as_i64().unwrap_or_default());
        if entries.is_empty() {
            cards = cards.child(self.scenario_notice("当前分类暂无可用场景，请切换分类。", cx));
        }
        for item in entries {
            let item = item.clone();
            cards = cards.child(
                scenario_card::card((&item, self.scenario_image(&item)), size, window, cx)
                    .on_click(cx.listener(move |this, _, w, cx| this.apply_scenario(&item, w, cx))),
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
                self.draft.update(cx, |input, cx| {
                    input.set_value(content, w, cx);
                    input.focus(w, cx);
                });
                self.status.clear();
            }
            Err(error) => self.status = format!("场景模板无法载入：{error}"),
        }
        cx.notify();
    }
}
