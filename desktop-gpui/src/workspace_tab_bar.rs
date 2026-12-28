use crate::{
    appearance::Colors,
    workspace::Workspace,
    workspace_tabs::{CloseTab, NextTab, PreviousTab, TabId},
};
use gpui_kit::{
    base::Button,
    component::{
        h_flex,
        menu::{ContextMenuExt, PopupMenuItem},
    },
    prelude::FluentBuilder,
    *,
};

pub fn init(cx: &mut App) {
    let (close, next, previous) = if cfg!(target_os = "macos") {
        ("cmd-w", "cmd-tab", "cmd-shift-tab")
    } else {
        ("ctrl-w", "ctrl-tab", "ctrl-shift-tab")
    };
    cx.bind_keys([
        KeyBinding::new(close, CloseTab, Some("NativeWorkspace")),
        KeyBinding::new(next, NextTab, Some("NativeWorkspace")),
        KeyBinding::new(previous, PreviousTab, Some("NativeWorkspace")),
    ]);
}
#[derive(Clone)]
struct DragTab {
    id: TabId,
    title: SharedString,
}
impl Render for DragTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        div()
            .rounded_full()
            .bg(c.panel)
            .px_3()
            .py_1()
            .shadow_sm()
            .text_xs()
            .child(self.title.clone())
    }
}
impl Workspace {
    pub(super) fn tab_strip(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut strip = h_flex()
            .id("conversation-tab-list")
            .role(Role::TabList)
            .aria_label("会话标签")
            .flex_1()
            .min_w_0()
            .h_full()
            .px_2()
            .items_center()
            .gap_1()
            .overflow_x_scroll()
            .track_scroll(&self.tabs.scroll);
        for &id in &self.tabs.order {
            strip = strip.child(self.tab_item(id, cx));
        }
        h_flex()
            .h(px(40.))
            .flex_shrink_0()
            .w_full()
            .min_w_0()
            .border_b_1()
            .border_color(c.border)
            .child(strip)
            .child(self.split_controls(cx))
    }
    fn tab_item(&self, id: TabId, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        let row = id.and_then(|id| {
            self.sessions
                .iter()
                .find(|r| r.id == id)
                .or_else(|| self.tabs.contexts.get(&id).map(|(_, r)| r))
        });
        let title = if id.is_none() {
            "新建会话"
        } else {
            row.and_then(|r| r.title.as_deref())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("未命名会话")
        };
        let active = id == self.tab_id();
        let hint = title.to_owned();
        let color = match row.map(|r| r.status.as_str()) {
            Some("completed") => rgb(0x22c55e).into(),
            Some("pending_review") => rgb(0x3b82f6).into(),
            Some("in_progress") => rgb(0xf59e0b).into(),
            Some("cancelled") => c.danger(),
            _ => c.muted_fg,
        };
        let key = id.unwrap_or_default() as usize;
        let tab = Button::new(("conversation-tab", key))
            .role(Role::Tab)
            .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
            .accessibility_label(format!("会话标签：{title}"))
            .selected(active)
            .h(px(28.))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(6.))
            .px_3()
            .rounded_full()
            .text_xs()
            .text_color(if active { c.foreground } else { c.muted_fg })
            .when(active, |b| b.bg(c.primary.opacity(0.1)))
            .hover(move |s| s.bg(c.primary.opacity(0.08)).text_color(c.foreground))
            .focus_visible(move |s| s.bg(c.primary.opacity(0.12)).text_color(c.primary_text()))
            .child(div().size(px(8.)).flex_shrink_0().rounded_full().bg(color))
            .child(div().id(("tab-title",key)).max_w(px(140.)).truncate()
                .tooltip(move|w,cx|gpui_kit::component::tooltip::Tooltip::new(hint.clone()).build(w,cx))
                .child(title.to_owned()))
            .child(
                Button::new(("close-chat-tab", key))
                    .accessibility_label(format!("关闭标签：{title}"))
                    .tooltip(|w,cx|gpui_kit::component::tooltip::Tooltip::new("关闭标签").build(w,cx))
                    .hover(move |v| v.bg(c.muted).text_color(c.foreground))
                    .focus_visible(move |v| v.bg(c.muted).text_color(c.primary_text()))
                    .size(px(16.)).flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .when(!active, |b| {
                        b.opacity(0.)
                            .group_hover("chat-tab", |s| s.opacity(1.))
                            .in_focus(|s| s.opacity(1.))
                    })
                    .child(crate::sidebar_controls::icon(
                        include_bytes!("../assets/dialog/X.svg"),
                        12.,
                    ))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        s.close_tab(id, w, cx);
                    })),
            )
            .on_click(cx.listener(move |s, _, w, cx| s.switch_tab(id, w, cx)));
        self.tab_wrapper(tab, (id, title), cx)
    }
    fn tab_wrapper(
        &self,
        tab: Button,
        (id, title): (TabId, &str),
        cx: &Context<Self>,
    ) -> AnyElement {
        let key = id.unwrap_or_default() as usize;
        let owner = cx.weak_entity();
        let drag = DragTab {
            id,
            title: title.to_owned().into(),
        };
        div()
            .id(("tab-wrapper", key))
            .group("chat-tab")
            .flex_shrink_0()
            .child(tab)
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |s, _, w, cx| s.close_tab(id, w, cx)),
            )
            .on_drag(drag, |d, _, _, cx| cx.new(|_| d.clone()))
            .on_drop::<DragTab>(
                cx.listener(move |s, d: &DragTab, _, cx| s.reorder_tab(d.id, id, cx)),
            )
            .context_menu(move |menu, _, _cx| {
                let move_owner=owner.clone();
                let mut menu = menu.item(PopupMenuItem::new("移动到新窗口").on_click(move |_,w,cx|{
                    let _=move_owner.update(cx,|s,cx|s.detach_chat(id,w,cx));
                }));
                for (op, label) in [(0, "关闭"), (1, "关闭其它")]
                {
                    let owner = owner.clone();
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, w, cx| {
                        let _ = owner.update(cx, |s, cx| s.close_tab_group(id, op, w, cx));
                    }));
                }
                let tile=owner.clone();
                let close=owner.clone();
                let tiled=owner.upgrade().is_some_and(|o|o.read(_cx).panes.tiled);
                menu.separator().item(PopupMenuItem::new(if tiled {"取消平铺"}else{"平铺显示"}).on_click(move |_,w,cx|{
                    let _=tile.update(cx,|s,cx|s.toggle_tiles(w,cx));
                })).separator().item(PopupMenuItem::new("关闭所有").on_click(move |_,w,cx|{
                    let _=close.update(cx,|s,cx|s.close_tab_group(id,2,w,cx));
                }))
            })
            .into_any_element()
    }
    pub(super) fn reorder_tab(&mut self, from: TabId, to: TabId, cx: &mut Context<Self>) {
        if from == to {
            return;
        }
        let index = |id| self.tabs.order.iter().position(|r| *r == id);
        if let (Some(from), Some(to)) = (index(from), index(to)) {
            let id = self.tabs.order.remove(from);
            self.tabs.order.insert(to, id);
            self.reveal_tab(cx);
            cx.notify();
        }
    }
    fn close_tab_group(&mut self, id: TabId, op: u8, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.pending {
            return;
        }
        if op == 0 {
            self.close_tab(id, w, cx);
            return;
        }
        if op == 1 {
            self.switch_tab(id, w, cx);
        }
        let others: Vec<_> = self
            .tabs
            .order
            .iter()
            .copied()
            .filter(|other| *other != self.tab_id())
            .collect();
        for other in others {
            self.close_tab(other, w, cx);
        }
        if op == 2 {
            self.close_tab(self.tab_id(), w, cx);
        }
    }
}
