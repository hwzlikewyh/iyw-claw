use super::*;
use gpui_kit::component::menu::DropdownMenu;

impl Resources {
    pub(super) fn panel_row(&self, item: &Item, side: &Sidebar, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let a = &item.artifact;
        let id = a.id as usize;
        let target = item.clone();
        let owner = cx.weak_entity();
        let context = owner.clone();
        let alternate = target.clone();
        let more = Button::new(("sidebar-more", id))
            .ghost()
            .size_6()
            .icon(Icon::from(IconName::Ellipsis).size_3p5())
            .accessibility_label("更多成果操作")
            .tooltip("更多成果操作")
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, cx| {
                Self::menu(menu, (owner.clone(), target.clone()), cx)
            });
        h_flex()
            .id(("sidebar-row", id))
            .group("artifact-row")
            .min_w_0()
            .rounded_md()
            .pr_1()
            .hover(move |v| v.bg(c.muted))
            .child(self.open_button(item, side, cx))
            .child(
                div()
                    .flex_shrink_0()
                    .opacity(0.)
                    .group_hover("artifact-row", |v| v.opacity(1.))
                    .in_focus(|v| v.opacity(1.))
                    .child(more),
            )
            .context_menu(move |menu, _, cx| Self::menu(menu, (context.clone(), alternate.clone()), cx))
    }

    fn open_button(&self, item: &Item, side: &Sidebar, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let a = &item.artifact;
        let id = a.id as usize;
        let (_, icon, color) = cards::kind(item);
        let click = item.clone();
        let meta = metadata(item, side);
        let hint = a.display_name.clone();
        gpui_kit::base::Button::new(("sidebar-open", id))
            .flex()
            .items_center()
            .min_w_0()
            .flex_1()
            .p_2()
            .gap_2()
            .accessibility_label(format!("查看成果 {}", a.display_name))
            .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .focus_visible(move |v| v.bg(c.muted).rounded_md())
            .child(
                h_flex()
                    .flex_shrink_0()
                    .size_8()
                    .rounded_md()
                    .justify_center()
                    .bg(rgb(color))
                    .border_1()
                    .border_color(white().opacity(0.2))
                    .child(Icon::from(icon).size_4().text_color(white())),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .items_start()
                    .child(div().max_w_full().text_sm().truncate().child(a.display_name.clone()))
                    .child(div().max_w_full().text_xs().truncate().text_color(c.muted_fg).child(meta)),
            )
            .when(matches!(a.status.as_str(), "missing" | "inaccessible"), |v| {
                v.child(Icon::from(IconName::CircleAlert).size_3p5().text_color(c.danger()))
            })
            .on_click(cx.listener(move |s, _, w, cx| s.preview(&click, w, cx)))
    }
}

fn metadata(item: &Item, side: &Sidebar) -> String {
    let a = &item.artifact;
    let mut label = if a.kind == "url" {
        url::Url::parse(&a.path).ok().and_then(|url| url.host_str().map(str::to_owned)).unwrap_or_else(|| "链接".into())
    } else {
        let path = std::path::Path::new(&a.path);
        let path = side.root.as_ref().and_then(|root| path.strip_prefix(root).ok()).unwrap_or(path);
        if path.is_absolute() {
            "外部位置".into()
        } else {
            path.parent()
                .and_then(|p| p.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("工作区根目录")
                .replace('\\', "/")
        }
    };
    if let Some(time) = crate::relative_time::local_date_text(&item.created_at, "%m/%d %H:%M") {
        label.push_str(&format!(" · {time}"));
    }
    match a.status.as_str() {
        "missing" => label.push_str(" · 成果已不存在"),
        "inaccessible" => label.push_str(" · 无法访问成果"),
        _ => {}
    }
    label
}
