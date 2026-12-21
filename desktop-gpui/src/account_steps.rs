use super::*;
use crate::dialog_controls::{text, Metrics};
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex, Icon},
    prelude::FluentBuilder,
};

impl Login {
    pub(super) fn steps(&self, cx: &mut Context<Self>) -> Div {
        let phase = self.flow["status"].as_str().unwrap_or("");
        let identity = phase == "identity_required";
        let empty = phase == "no_workspace";
        let (title, hint) = if identity {
            (
                "欢迎加入爱原物",
                "选择你的创作身份，本次首次登录使用个人空间。",
            )
        } else if empty {
            (
                "创建你的第一个空间",
                "当前账号没有可用空间，可以创建个人空间后继续。",
            )
        } else {
            ("选择一个空间", "账号已验证，请选择本次使用的空间。")
        };
        let glyph = if identity {
            include_bytes!("../assets/account/Palette.svg").as_slice()
        } else {
            include_bytes!("../assets/account/BriefcaseBusiness.svg").as_slice()
        };
        let top = v_flex()
            .child(
                h_flex()
                    .size(px(40.))
                    .rounded(px(14.))
                    .justify_center()
                    .bg(self.colors.primary.opacity(0.07))
                    .child(Icon::default().data(glyph).size(px(20.))),
            )
            .child(
                div()
                    .mt(px(12.))
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(text(title)),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_xs()
                    .text_color(self.colors.muted_fg)
                    .child(text(hint)),
            );
        let choices = if identity {
            self.identity_options(cx)
        } else if empty {
            h_flex()
                .p_4()
                .gap_3()
                .rounded(px(14.))
                .border_1()
                .border_color(self.colors.border)
                .child(
                    Icon::default()
                        .data(include_bytes!("../assets/account/UserRound.svg"))
                        .size(px(20.)),
                )
                .child(text("个人空间"))
        } else {
            self.space_options(cx)
        };
        v_flex()
            .gap(px(20.))
            .child(top)
            .child(choices)
            .when(!self.error.is_empty(), |v| v.child(self.inline_error()))
            .child(
                Metrics::new(self.scale.get(), cx)
                    .button(
                        "continue-account",
                        if empty {
                            "创建个人空间并继续"
                        } else {
                            "继续"
                        },
                        true,
                    )
                    .rounded(px(14.))
                    .h(px(40.))
                    .bg(self.colors.primary)
                    .disabled(self.busy || (!empty && !identity && self.choice.is_empty()))
                    .child(
                        Icon::default()
                            .data(include_bytes!("../assets/account/ArrowRight.svg"))
                            .size(px(14.)),
                    )
                    .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
            )
            .child(
                self.link("other-account", "使用其他账号登录")
                    .disabled(self.busy)
                    .h(px(32.))
                    .text_color(self.colors.muted_fg)
                    .on_click(cx.listener(|s, _, w, cx| s.switch(Mode::Wechat, w, cx))),
            )
    }
    fn identity_options(&self, cx: &Context<Self>) -> Div {
        let mut list = div().grid().grid_cols(2).gap(px(12.));
        for (key, name, hint, icon) in [
            (
                "customer",
                "我是需求方",
                "寻找设计服务与灵感",
                include_bytes!("../assets/account/UserRound.svg").as_slice(),
            ),
            (
                "designer",
                "我是设计师",
                "创作、接单与分享作品",
                include_bytes!("../assets/account/Palette.svg").as_slice(),
            ),
        ] {
            let active = self.choice == key || (self.choice.is_empty() && key == "customer");
            list = list.child(
                Button::new(key)
                    .accessibility_label(name)
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(12.))
                    .p_4()
                    .relative()
                    .rounded(px(14.))
                    .border_1()
                    .border_color(self.colors.border)
                    .disabled(self.busy)
                    .when(active, |b| {
                        b.bg(self.colors.primary.opacity(0.05))
                            .border_color(rgb(0x8aaffd))
                            .child(
                                div().absolute().right_3().top_3().child(
                                    Icon::default()
                                        .data(include_bytes!("../assets/account/Check.svg"))
                                        .size(px(14.)),
                                ),
                            )
                    })
                    .child(
                        Icon::default()
                            .data(icon)
                            .size(px(20.))
                            .text_color(self.colors.primary),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .child(text(name)),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(self.colors.muted_fg)
                            .child(text(hint)),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.choice = key.into();
                        cx.notify();
                    })),
            );
        }
        list
    }
    fn space_options(&self, cx: &Context<Self>) -> Div {
        let mut list = v_flex().gap(px(6.));
        let spaces = self.flow["workspaces"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        for company in [false, true] {
            let mut group = spaces
                .iter()
                .filter(|s| (s["org_flag"] == 2) == company)
                .peekable();
            if group.peek().is_none() {
                continue;
            }
            list = list.child(
                div()
                    .px_2()
                    .pt_2()
                    .pb_1()
                    .text_size(px(10.))
                    .text_color(self.colors.muted_fg)
                    .child(text(if company {
                        "企业空间"
                    } else {
                        "个人空间"
                    })),
            );
            for space in group {
                let Some(id) = space["org_code"].as_str() else {
                    continue;
                };
                let key = id.to_owned();
                let label = space["name"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("未命名空间")
                    .to_owned();
                let enabled = space["enabled"] == true;
                let desc = if !enabled {
                    "已被企业管理员停用"
                } else if !company {
                    "仅你可访问"
                } else if space["is_own_create"] == true {
                    "由我创建"
                } else {
                    "企业成员"
                };
                let glyph = if company {
                    include_bytes!("../assets/account/Building2.svg").as_slice()
                } else {
                    include_bytes!("../assets/account/UserRound.svg").as_slice()
                };
                list = list.child(
                    Button::new(SharedString::from(format!("space:{id}")))
                        .accessibility_label(label.clone())
                        .flex()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .p_2()
                        .rounded(px(14.))
                        .disabled(self.busy || !enabled)
                        .when(self.choice == id, |b| {
                            b.bg(self.colors.primary.opacity(0.07))
                        })
                        .child(Icon::default().data(glyph).size(px(18.)))
                        .child(
                            v_flex().flex_1().items_start().child(text(label)).child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(self.colors.muted_fg)
                                    .child(text(desc)),
                            ),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.choice = key.clone();
                            cx.notify();
                        })),
                );
            }
        }
        list
    }
}
