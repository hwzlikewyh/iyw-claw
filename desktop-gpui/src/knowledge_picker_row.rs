use super::tree::{Row, RowKind};
use super::*;
use crate::appearance::Colors;
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{checkbox::Checkbox, h_flex, Disableable, Icon},
    prelude::FluentBuilder,
};
impl Picker {
    pub(super) fn choice_row(&self, (index, row): (usize, &Row), cx: &Context<Self>) -> Div {
        let RowKind::Choice {
            item,
            checked,
            partial,
            disabled,
            open,
            status,
            automatic,
        } = &row.kind
        else {
            return div();
        };
        let c = Colors::get(cx);
        let choice = item.clone();
        let checkbox = Checkbox::new(("knowledge-choice", index))
            .checked(*checked)
            .indeterminate(!checked && *partial)
            .disabled(*disabled || self.saving)
            .accessibility_label(format!("选择 {}", item.name))
            .on_click(cx.listener(move |s, _, _, cx| s.toggle(&choice, cx)));
        h_flex()
            .w_full()
            .text_sm()
            .h(px(40.))
            .pl(px(28. * row.level as f32))
            .pr_3()
            .gap_2()
            .rounded(px(4.))
            .hover(move |s| s.bg(c.muted.opacity(0.5)))
            .when(*checked, |s| s.bg(c.muted.opacity(0.4)))
            .child(self.expander((index, item, *open, *automatic), cx))
            .child(checkbox)
            .child(choice_icon(open.is_some()))
            .child(self.choice_label((index, item, *disabled), cx))
            .child(
                div()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .flex_shrink_0()
                    .child(status.clone()),
            )
    }

    fn choice_label(
        &self,
        (index, item, disabled): (usize, &Choice, bool),
        cx: &Context<Self>,
    ) -> Button {
        let choice = item.clone();
        Button::new(("knowledge-choice-label", index))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .justify_start()
            .text_left()
            .disabled(disabled || self.saving)
            .accessibility_label(item.name.clone())
            .child(div().truncate().child(item.name.clone()))
            .on_click(cx.listener(move |s, _, _, cx| s.toggle(&choice, cx)))
    }

    fn expander(
        &self,
        (index, item, open, automatic): (usize, &Choice, Option<bool>, bool),
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(open) = open else {
            return div().w(px(36.)).flex_shrink_0().into_any_element();
        };
        let id = item.id.clone();
        let c = Colors::get(cx);
        let hint = if open { "收起文件夹" } else { "展开文件夹" };
        Button::new(("knowledge-expand", index))
            .size(px(36.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .disabled(automatic || self.saving)
            .aria_expanded(open).rounded_full()
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint).build(w, cx))
            .hover(move |v| v.bg(c.muted))
            .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
            .accessibility_label(format!(
                "{} {}",
                if open { "收起" } else { "展开" },
                item.name
            ))
            .child(
                Icon::from(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size(px(16.)),
            )
            .on_click(cx.listener(move |s, _, _, cx| s.expand(&id, cx)))
            .into_any_element()
    }
}

fn choice_icon(folder: bool) -> Icon {
    Icon::from(if folder {
        IconName::Folder
    } else {
        IconName::FileText
    })
    .size(px(16.))
    .flex_shrink_0()
}
