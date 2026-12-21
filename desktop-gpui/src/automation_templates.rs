use super::*;
impl Automations {
    pub(super) fn open_gallery(&mut self, cx: &mut Context<Self>) {
        self.screen = Screen::Gallery;
        let api = self.api.clone();
        cx.spawn(async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Vec<Value>>("automation_template_list", json!({})) })
                .await;
            let _ = owner.update(cx, |s, cx| {
                match result {
                    Ok(items) => s.templates = items,
                    Err(e) => s.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn template_card(
        &self,
        (index, template): (usize, &Value),
        labels: &Value,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let c = Colors::get(cx);
        let name = labels[s(template, "title_key")].as_str().unwrap_or("自动化模板").to_owned();
        let description = labels[s(template, "description_key")].as_str().unwrap_or_default();
        let (icon, color) = presentation(s(template, "template_key"));
        let schedule = if template["trigger_kind"] == "schedule" {
            records::schedule(s(template, "cron"))
        } else {
            "手动".into()
        };
        let prompt = template["prompt"].clone();
        let cron = template["cron"].clone();
        let card = template_button(("automation-template", index), &name, c)
            .child(badge(icon, color))
            .child(template_text(&name, description, c))
            .child(div().mt_auto().px_2().py_0p5().rounded_full()
                .bg(c.muted).text_color(c.muted_fg).text_size(rems(0.6875))
                .line_height(rems(1.125)).child(schedule))
            .on_click(cx.listener(move |s, _, w, cx| {
                s.edit(Some(json!({
                    "name":name,"cron":cron,"agent_type":"claude_code",
                    "config":{"display_text":prompt,"config_values":{}}
                })), w, cx)
            }));
        crate::control_motion::tint(card, c.panel, c.panel.blend(c.primary.opacity(0.04)))
    }

    pub(super) fn gallery_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let messages = &crate::native_language::active_catalog()["Automations"];
        let width = if self.width > px(0.) { self.width } else { w.viewport_size().width };
        let columns = if width < w.rem_size() * 40. { 1 } else if width < w.rem_size() * 48. { 2 } else { 3 };
        let name = messages["blankTitle"].as_str().unwrap_or("空白自动化");
        let hint = messages["blankDesc"].as_str().unwrap_or("从零配置一个智能体任务。");
        let blank = template_button(("blank-automation", 0), name, c)
            .border_dashed()
            .child(badge(IconName::Plus, c.muted_fg))
            .child(template_text(name, hint, c))
            .on_click(cx.listener(|s, _, w, cx| s.edit(None, w, cx)));
        let mut grid = div().grid().grid_cols(columns).gap_3()
            .child(crate::control_motion::tint(blank, c.background, c.muted));
        for (index, template) in self.templates.iter().enumerate() {
            grid = grid.child(self.template_card((index, template), messages, cx));
        }
        v_flex().gap_5()
            .child(h_flex().child(
                self.button("back-gallery", "返回定时任务", cx)
                    .gap_1p5().flex_row_reverse()
                    .child(Icon::from(IconName::ArrowLeft).size_4())
                    .on_click(cx.listener(|s, _, w, cx| s.change_screen(Screen::Tasks, w, cx))),
            ))
            .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(text("新建自动化")))
            .child(grid)
    }
}

use gpui_kit::{assets::IconName, component::Icon};

fn template_button(id: (&'static str, usize), name: &str, c: Colors) -> gpui_kit::base::Button {
    gpui_kit::base::Button::new(id).accessibility_label(name.to_owned())
        .flex().flex_col().items_start().justify_start().text_left().min_w_0()
        .p_4().gap_2().rounded(rems(0.875)).border_1().border_color(c.border)
        .focus_visible(move |b| b.border_color(c.primary))
        .active(move |b| b.bg(c.primary.opacity(0.12)).border_color(c.primary))
}

fn template_text(name: &str, description: &str, c: Colors) -> Div {
    v_flex().min_w_0().gap_2()
        .child(div().text_sm().line_height(rems(1.25)).font_weight(FontWeight::MEDIUM).child(name.to_owned()))
        .child(div().text_xs().line_height(rems(1.125)).line_clamp(2)
            .text_color(c.muted_fg).child(description.to_owned()))
}

fn badge(icon: IconName, color: Hsla) -> Div {
    h_flex().justify_center().size_9().rounded_md().bg(color.opacity(0.1))
        .child(Icon::from(icon).size_5().text_color(color))
}

fn presentation(key: &str) -> (IconName, Hsla) {
    let (icon, tone) = match key {
        "product-detail-design-review" => (IconName::ScanSearch, 0x3b82f6),
        "campaign-landing-page" => (IconName::Package, 0xf59e0b),
        "checkout-experience-audit" => (IconName::FlaskConical, 0x10b981),
        "design-system-sweep" => (IconName::ListChecks, 0x8b5cf6),
        "storefront-home-redesign" => (IconName::Wrench, 0xf97316),
        "product-selling-points" => (IconName::Tag, 0x0ea5e9),
        "competitor-commerce-analysis" => (IconName::ShieldCheck, 0xf43f5e),
        _ => (IconName::CalendarClock, 0x64748b),
    };
    (icon, rgb(tone).into())
}
