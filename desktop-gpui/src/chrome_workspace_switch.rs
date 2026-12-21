use crate::{
    account_data::{AccountSpace, Profile},
    appearance::Colors,
    motion::DialogLayout,
    native_dialog::NativeDialog,
    service::Service,
    workspace::Workspace,
};
use gpui_kit::{
    assets::IconName,
    base::{Button, ElementExt},
    component::{
        button::Button as Trigger,
        h_flex,
        tooltip::Tooltip,
        v_flex, ActiveTheme, Disableable, Icon,
    },
    prelude::FluentBuilder,
    *,
};
use std::rc::Rc;
#[path = "space_switch_confirmation.rs"]
mod confirmation;
#[path = "space_switch_sync.rs"]
mod sync;

#[derive(Default)]
pub(crate) struct SpacePicker {
    syncing: bool,
    sync_notice: Option<String>,
}
impl Workspace {
    pub(crate) fn workspace_switch(&self, compact: bool, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        let anchor = self.title_popover.spaces.clone();
        let profile = &self.home.account.profile;
        let label = if profile.workspace_pending {
            "空间确认中"
        } else {
            profile.org_name.as_deref().unwrap_or("个人空间")
        };
        let hint = format!("切换工作空间 · {label}");
        Button::new("workspace-switch")
            .occlude()
            .flex()
            .items_center()
            .gap_1()
            .rounded(px(6.))
            .h(rems(1.5))
            .px(rems(0.375))
            .text_size(rems(0.6875))
            .on_prepaint(move |b, _, _| anchor.set(b))
            .accessibility_label("切换工作空间")
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .hover(move |v| v.bg(c.primary.opacity(0.14)))
            .focus_visible(move |v| v.bg(c.primary.opacity(0.14)))
            .bg(c.primary.opacity(0.08))
            .text_color(c.primary_text())
            .when(compact, |b| b.size(px(26.)).px_0().justify_center()
                .child(Icon::from(IconName::Building2).size(px(14.))))
            .when(!compact, |b| b
                .child(Icon::from(IconName::Building2).size(rems(0.875)))
                .child(div().max_w(rems(8.25)).truncate().child(label.to_owned()))
                .child(Icon::from(IconName::ChevronDown).size(rems(0.75))))
            .on_click(cx.listener(|s, _, w, cx| {
                s.toggle_title_popover(crate::title_popover::Panel::Space, w, cx);
            }))
    }
}

type Host = WeakEntity<Workspace>;
pub(crate) fn picker(workspace: &Workspace, host: Host, w: &Window, cx: &App) -> Div {
    let profile = &workspace.home.account.profile;
    let c = Colors::get(cx);
    let mut rows = v_flex()
        .id("space-options")
        .max_h(w.viewport_size().height * 0.5)
        .overflow_y_scroll()
        .gap_1();
    for (company, label) in [(false, "个人空间"), (true, "企业空间")] {
        let list: Vec<_> = profile
            .org_list
            .iter()
            .filter(|s| (s.org_flag == 2) == company)
            .collect();
        if list.is_empty() {
            continue;
        }
        rows = rows.child(
            div()
                .px_2()
                .pt_2()
                .pb_1()
                .text_size(rems(0.625))
                .text_color(c.muted_fg)
                .child(label),
        );
        for space in list {
            rows = rows.child(space_row(space, profile.org_code.as_deref(), &host, c));
        }
    }
    if profile.org_list.is_empty() {
        let owner = host.clone();
        rows = rows.child(
            Button::new("reload-spaces")
                .accessibility_label("刷新空间列表")
                .child("刷新空间列表")
                .on_click(move |_, w, cx| {
                    let _ = owner.update(cx, |s, cx| s.refresh_account(w, cx));
                }),
        );
    }
    v_flex()
        .w(rems(19.)
            .to_pixels(w.rem_size())
            .min(w.viewport_size().width - w.rem_size() * 1.5))
        .p_2()
        .gap_2()
        .rounded(rems(0.875))
        .border_1()
        .border_color(c.border)
        .bg(cx.theme().popover)
        .shadow_lg()
        .child(
            v_flex()
                .px(rems(0.625))
                .pt_2()
                .pb_3()
                .gap_1()
                .border_b_1()
                .border_color(c.border)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("切换空间"),
                )
                .child(
                    div()
                        .text_size(rems(0.625))
                        .text_color(c.muted_fg)
                        .child("一个账号，连接你的团队"),
                ),
        )
        .children(sync::notice(workspace, &host, cx))
        .child(rows)
        .child(
            h_flex()
                .gap_1()
                .px_2()
                .py_2()
                .border_t_1()
                .border_color(c.border)
                .text_size(rems(0.625))
                .text_color(c.muted_fg)
                .child(Icon::from(IconName::Folder).size(rems(0.75)))
                .child("本地项目、文件与对话记录会保留。"),
        )
}

fn space_row(space: &AccountSpace, current: Option<&str>, host: &Host, c: Colors) -> Button {
    let selected = current == Some(space.org_code.as_str());
    let company = space.org_flag == 2;
    let name = if space.name.trim().is_empty() {
        "未命名空间".into()
    } else {
        space.name.clone()
    };
    let scope = space.clone();
    let owner = host.clone();
    let subtitle = if !space.enabled {
        "空间已停用"
    } else if !company {
        "仅你可访问"
    } else if space.is_own_create {
        "由我创建"
    } else {
        "企业成员"
    };
    Button::new(SharedString::from(format!("space-{}", space.org_code)))
        .accessibility_label(name.clone())
        .selected(selected)
        .disabled(!space.enabled)
        .flex()
        .w_full()
        .min_w_0()
        .items_center()
        .gap_3()
        .rounded(rems(0.625))
        .px(rems(0.625))
        .py_3()
        .when(selected, |b| {
            b.bg(c.primary.opacity(0.10)).text_color(c.primary_text())
        })
        .when(!selected, |b| b.hover(move |s| s.bg(c.muted.opacity(0.6))))
        .child(
            h_flex()
                .size(rems(2.25))
                .justify_center()
                .rounded(rems(0.75))
                .border_1()
                .border_color(c.primary.opacity(0.10))
                .bg(c.primary.opacity(0.05))
                .text_color(c.primary_text())
                .child(
                    Icon::from(if company {
                        IconName::Building2
                    } else {
                        IconName::UserRound
                    })
                    .size(rems(1.)),
                ),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .items_start()
                .gap_1()
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(rems(0.625))
                        .text_color(c.muted_fg)
                        .child(subtitle),
                ),
        )
        .when(selected, |b| {
            b.child(Icon::from(IconName::Check).size(rems(0.875)))
        })
        .on_click(move |_, w, cx| {
            if selected {
                return;
            }
            let _ = owner.update(cx, |s, cx| {
                s.close_title_popover(w, cx);
                s.confirm_space(scope.clone(), w, cx);
            });
        })
}
