use super::*;
use gpui_kit::component::menu::DropdownMenu;

impl Resources {
    pub(in crate::resource_page) fn panel_row(
        &self,
        item: &Item,
        w: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
            .when(self.sidebar.is_none(), |v| {
                v.child(
                    div()
                        .pl_2()
                        .child(self.select_file(a.id, &a.display_name, cx)),
                )
            })
            .child(self.open_button(item, w, cx))
            .child(
                div()
                    .flex_shrink_0()
                    .opacity(0.)
                    .group_hover("artifact-row", |v| v.opacity(1.))
                    .in_focus(|v| v.opacity(1.))
                    .child(more),
            )
            .context_menu(move |menu, _, cx| {
                Self::menu(menu, (context.clone(), alternate.clone()), cx)
            })
    }

    fn open_button(
        &self,
        item: &Item,
        w: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = Colors::get(cx);
        let a = &item.artifact;
        let id = a.id as usize;
        let click = item.clone();
        let root = self.sidebar.as_ref().and_then(|side| side.root.as_deref());
        let meta =
            crate::artifact_kind::metadata((&a.kind, &a.path, &a.status), &item.created_at, root);
        let glyph = self.list_glyph(item, w, cx);
        gpui_kit::base::Button::new(("sidebar-open", id))
            .flex()
            .items_center()
            .min_w_0()
            .flex_1()
            .p_2()
            .gap_2()
            .accessibility_label(if self.sidebar.is_some() {
                format!("查看成果 {}", a.display_name)
            } else {
                a.display_name.clone()
            })
            .focus_visible(move |v| v.bg(c.muted).rounded_md())
            .child(glyph)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .items_start()
                    .child(
                        div()
                            .max_w_full()
                            .text_sm()
                            .truncate()
                            .child(a.display_name.clone()),
                    )
                    .child(
                        div()
                            .max_w_full()
                            .text_xs()
                            .truncate()
                            .text_color(c.muted_fg)
                            .child(meta),
                    ),
            )
            .when(
                matches!(a.status.as_str(), "missing" | "inaccessible"),
                |v| {
                    v.child(
                        Icon::from(IconName::CircleAlert)
                            .size_3p5()
                            .text_color(c.danger()),
                    )
                },
            )
            .on_click(cx.listener(move |s, _, w, cx| s.preview(&click, w, cx)))
    }
    fn list_glyph(&self, item: &Item, w: Option<&mut Window>, cx: &mut App) -> Div {
        let (kind, icon, color) = cards::kind(item);
        let a = &item.artifact;
        let base = h_flex()
            .size_8()
            .rounded_md()
            .flex_shrink_0()
            .justify_center()
            .overflow_hidden();
        if let Some(w) = w.filter(|_| kind == "图片" && a.status == "available") {
            let key = format!("resource-list:{}:{}", a.id, item.last_checked_at).into();
            let api = (a.kind == "url").then(|| self.api.clone());
            return base.child(crate::artifact_thumbnail::tile((key, &a.path, api), w, cx));
        }
        base.bg(rgb(color))
            .border_1()
            .border_color(white().opacity(0.2))
            .child(Icon::from(icon).size_4().text_color(white()))
    }
}
