use super::*;

const EDGE: Pixels = px(8.);
const CARET_GAP: Pixels = px(4.);
const MENU_PRIORITY: usize = 102;
const REFERENCE_WIDTH: f32 = 20.;
const REFERENCE_HEIGHT: f32 = 18.;
const REFERENCE_CHROME: f32 = 2.5; // 标签栏和列表内边距，另加三条 1px 边框
const OPTION_HEIGHT: f32 = 2.;
const KNOWLEDGE_HEIGHT: f32 = 2.75;
const SKILL_ROW: Pixels = px(32.);
const SKILL_ROWS: usize = 6;

impl ComposerField {
    pub(in crate::composer_field) fn suggestion_menu(
        &self,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let trigger = self.suggestions.query.as_ref()?.trigger;
        if trigger == '/' && self.suggestions.rows.is_empty() {
            return None;
        }
        let input = self.input.read(cx);
        if !input.focus_handle(cx).is_focused(w) {
            return None;
        }
        if trigger == '@' {
            return Some(reference_popup(self.input.clone(), self.mention_panel(w, cx)));
        }
        let popup = anchored()
            .anchor(Anchor::BottomLeft)
            .position(input.input_bounds().origin)
            .snap_to_window_with_margin(Edges::all(px(4.)))
            .child(self.skill_panel(w, cx));
        Some(
            deferred(popup)
                .with_priority(MENU_PRIORITY)
                .into_any_element(),
        )
    }

    fn mention_panel(&self, w: &Window, cx: &Context<Self>) -> Div {
        let menu = &self.suggestions;
        let group = menu.active_group();
        let rem = w.rem_size();
        let height = (w.viewport_size().height - EDGE * 2.).min(rem * REFERENCE_HEIGHT);
        let available = (height - rem * REFERENCE_CHROME - px(3.)).max(px(0.));
        let mut body = v_flex().min_h_0().p_1();
        let mut list = div()
            .id("composer-reference-options")
            .role(Role::ListBox)
            .aria_label(format!("引用类型：{}", group.label()));
        if menu.rows.is_empty() {
            body = body.child(self.reference_empty(cx));
        } else {
            let row = if group == reference_tabs::Group::Knowledge {
                KNOWLEDGE_HEIGHT
            } else {
                OPTION_HEIGHT
            };
            let count = menu.rows.len() + usize::from(menu.show_more_hint());
            list = list.child(self.options(count, available.min(rem * row * count as f32), cx));
        }
        reference_surface(w, cx)
            .child(self.reference_tabs(cx))
            .child(body.child(list))
    }

    fn skill_panel(&self, w: &Window, cx: &Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let list = v_flex()
            .occlude()
            .p_1()
            .rounded_lg()
            .border_1()
            .border_color(colors.border)
            .bg(colors.panel)
            .text_color(colors.foreground)
            .text_sm()
            .shadow_md()
            .w(px(300.).min(w.viewport_size().width - EDGE * 2.));
        let count = self.suggestions.rows.len();
        if count > 0 {
            return list.child(self.options(count, SKILL_ROW * count.min(SKILL_ROWS) as f32, cx));
        }
        if self.suggestions.error {
            return list.child(
                Button::new("retry-hash-skills")
                    .child("重试加载技能")
                    .on_click(cx.listener(|s, _, _, cx| {
                        if !s.suggestions.loading {
                            s.fetch_skills(cx);
                        }
                    })),
            );
        }
        list.child(div().px_2().py_1().child(if self.suggestions.loading {
            "正在加载技能…"
        } else {
            "没有匹配的技能"
        }))
    }

    fn options(&self, count: usize, height: Pixels, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        uniform_list("composer-suggestions", count, move |range, _, cx| {
            let Some(field) = owner.upgrade() else {
                return Vec::new();
            };
            field.update(cx, |s, cx| {
                range.filter_map(|i| s.option(i, cx)).collect::<Vec<_>>()
            })
        })
        .track_scroll(&self.suggestions.scroll)
        .h(height)
    }

    fn option(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let menu = &self.suggestions;
        let trigger = menu.query.as_ref()?.trigger;
        if trigger == '@' && index == menu.rows.len() && menu.show_more_hint() {
            return Some(more_hint(cx));
        }
        let choice = menu.candidate(trigger, *menu.rows.get(index)?)?;
        let selected = menu.selected == index;
        let button = Button::new(("composer-suggestion", index))
            .accessibility_label(choice.label().to_owned())
            .aria_selected(selected)
            .focusable(false)
            .w_full()
            .flex()
            .items_center()
            .px_2()
            .rounded_md()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, w, cx| {
                    w.prevent_default();
                    s.choose_skill(index, w, cx);
                    cx.stop_propagation();
                }),
            );
        let button = if trigger == '@' {
            choice
                .option_content(button, selected, cx)
                .on_hover(cx.listener(move |s, hovered: &bool, _, cx| {
                    if *hovered
                        && index < s.suggestions.rows.len()
                        && s.suggestions.selected != index
                    {
                        s.suggestions.selected = index;
                        cx.notify();
                    }
                }))
        } else {
            let muted = cx.theme().muted;
            button
                .role(Role::Button)
                .h(SKILL_ROW)
                .when(selected, |b| b.bg(muted))
                .hover(move |b| b.bg(muted))
                .child(div().truncate().child(choice.label().to_owned()))
        };
        Some(button.into_any_element())
    }
}

#[path = "composer_reference_option.rs"]
mod option;

pub(crate) fn reference_surface(w: &Window, cx: &App) -> Div {
    let viewport = w.viewport_size();
    let rem = w.rem_size();
    v_flex()
        .occlude()
        .overflow_hidden()
        .rounded_xl()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .text_sm()
        .shadow_lg()
        .w((rem * REFERENCE_WIDTH).min(viewport.width - EDGE * 2.))
        .max_h((rem * REFERENCE_HEIGHT).min(viewport.height - EDGE * 2.))
}

pub(crate) fn reference_popup(input: Entity<TextareaState>, panel: Div) -> AnyElement {
    deferred(at_caret(input, panel.into_any_element()))
        .with_priority(MENU_PRIORITY)
        .into_any_element()
}

// 输入框完成本帧预布局后再取插入点，换行、滚动和缩放都使用当前坐标。
fn at_caret(input: Entity<TextareaState>, mut panel: AnyElement) -> AnyElement {
    canvas(
        move |_, w, cx| {
            let geometry = input.read(cx).prepaint_caret_geometry()?;
            let viewport = w.viewport_size();
            let size = panel.layout_as_root(viewport.map(AvailableSpace::Definite), w, cx);
            let cursor = geometry.cursor_bounds().origin;
            let top = cursor.y + geometry.scroll_offset().y;
            let bottom = top + geometry.line_height();
            let above = top - EDGE;
            let below = viewport.height - bottom - EDGE;
            let y = if above >= size.height + CARET_GAP || above >= below {
                top - CARET_GAP - size.height
            } else {
                bottom + CARET_GAP
            };
            let x = cursor.x.min(viewport.width - size.width - EDGE).max(EDGE);
            let y = y.min(viewport.height - size.height - EDGE).max(EDGE);
            panel.prepaint_at(point(w.pixel_snap(x), w.pixel_snap(y)), w, cx);
            Some(panel)
        },
        |_, panel, w, cx| {
            if let Some(mut panel) = panel {
                panel.paint(w, cx);
            }
        },
    )
    .absolute()
    .into_any_element()
}

fn more_hint(cx: &App) -> AnyElement {
    div()
        .h(rems(OPTION_HEIGHT))
        .px_2()
        .py_1()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child("还有更多结果，继续输入以筛选")
        .into_any_element()
}
