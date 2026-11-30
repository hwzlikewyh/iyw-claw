use crate::{service::Project, workspace::Workspace};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{
        button::Button as Trigger,
        h_flex,
        input::{Input, InputEvent, InputState},
        popover::{Popover, PopoverState},
        v_flex, ActiveTheme, Icon,
    },
    prelude::FluentBuilder,
    *,
};

struct FolderPicker {
    owner: WeakEntity<Workspace>,
    popup: Option<WeakEntity<PopoverState>>,
    query: Entity<InputState>,
    active: usize,
    scroll: ScrollHandle,
}

pub(super) fn picker(trigger: Trigger, w: &mut Window, cx: &mut Context<Workspace>) -> impl IntoElement {
    let owner = cx.weak_entity();
    let panel = w.use_keyed_state("composer-folder-search", cx, move |w, cx| {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder("搜索文件夹..."));
        cx.subscribe(&query, |s: &mut FolderPicker, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                s.active = 0;
                s.scroll.scroll_to_item(0);
                cx.notify();
            }
        })
        .detach();
        FolderPicker { owner, query, popup: None, active: 0, scroll: ScrollHandle::new() }
    });
    let focus = panel.read(cx).query.focus_handle(cx);
    let opened = panel.clone();
    Popover::new("composer-folder-picker")
        .anchor(Anchor::BottomLeft)
        .track_focus(&focus)
        .appearance(false)
        .p_0()
        .trigger(trigger)
        .on_open_change(move |open, w, cx| {
            if *open {
                opened.update(cx, |s, cx| {
                    s.active = 0;
                    s.scroll.scroll_to_item(0);
                    s.query.update(cx, |q, cx| {
                        q.set_value("", w, cx);
                        q.focus(w, cx)
                    });
                });
            }
        })
        .content(move |_, _, cx| {
            let popup = cx.weak_entity();
            panel.update(cx, |s, _| s.popup = Some(popup));
            panel.clone()
        })
}

impl FolderPicker {
    fn projects(&self, cx: &App) -> Vec<Project> {
        let Some(owner) = self.owner.upgrade() else { return vec![] };
        let query = self.query.read(cx).value().trim().to_lowercase();
        owner
            .read(cx)
            .projects
            .iter()
            .filter(|p| p.parent_id.is_none() && p.kind != "chat")
            .filter(|p| {
                let label = format!("{} {}", p.name, p.path).to_lowercase();
                query.split_whitespace().all(|word| label.contains(word))
            })
            .cloned()
            .collect()
    }

    fn choose(&self, id: Option<i32>, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(popup) = &self.popup {
            let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
        }
        let _ = self.owner.update(cx, |s, cx| {
            let project = id.and_then(|id| s.projects.iter().find(|p| p.id == id).cloned());
            if id.is_none() || project.is_some() {
                s.change_composer_folder(project, w, cx);
            }
        });
    }

    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if !matches!(key, "up" | "down" | "enter")
            || self.query.update(cx, |q, cx| q.marked_text_range(w, cx).is_some())
        {
            return;
        }
        let rows = self.projects(cx);
        self.active = match key {
            "up" => self.active.saturating_sub(1).min(rows.len()),
            "down" => (self.active + 1).min(rows.len()),
            _ => {
                self.choose(rows.get(self.active).map(|p| p.id), w, cx);
                cx.stop_propagation();
                return;
            }
        };
        if self.active < rows.len() {
            self.scroll.scroll_to_item(self.active);
        }
        cx.notify();
        cx.stop_propagation();
    }

    fn row(
        &self,
        project: Option<&Project>,
        (index, selected): (usize, Option<i32>),
        cx: &mut Context<Self>,
    ) -> Button {
        let id = project.map(|p| p.id);
        let name = project.map_or("无文件夹模式", |p| p.name.as_str()).to_owned();
        let accent = cx.theme().accent;
        let icon = if project.is_some() { IconName::Folder } else { IconName::MessageSquare };
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .child(div().truncate().text_sm().font_weight(FontWeight::MEDIUM).child(name.clone()))
            .children(project.map(|p| {
                div().truncate().text_xs().text_color(cx.theme().muted_foreground).child(p.path.clone())
            }));
        let label = project.map_or_else(|| name.clone(), |p| format!("{name}  {}", p.path));
        Button::new(("composer-folder-choice", index))
            .role(Role::ListBoxOption)
            .selected(selected == id)
            .accessibility_label(label)
            .w_full()
            .flex()
            .items_center()
            .justify_start()
            .text_left()
            .px_2()
            .py(rems(0.375))
            .gap_2()
            .rounded(px(4.))
            .when(self.active == index, |b| b.bg(accent))
            .hover(move |b| b.bg(accent))
            .on_hover(cx.listener(move |s, over: &bool, w, cx| {
                if *over && !w.last_input_was_keyboard() && s.active != index {
                    s.active = index;
                    cx.notify();
                }
            }))
            .child(Icon::from(icon).size(rems(1.)).flex_shrink_0())
            .child(text)
            .children((selected == id).then(|| Icon::from(IconName::Check).size(rems(1.)).flex_shrink_0()))
            .on_click(cx.listener(move |s, _, w, cx| s.choose(id, w, cx)))
    }
}

impl Render for FolderPicker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let projects = self.projects(cx);
        let selected = self
            .owner
            .upgrade()
            .and_then(|s| s.read(cx).composer_folder().map(|p| p.parent_id.unwrap_or(p.id)));
        self.active = self.active.min(projects.len());
        let list = v_flex()
            .id("composer-folder-list")
            .role(Role::ListBox)
            .aria_label("工作目录")
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p_1()
            .max_h(px(258.))
            .children(projects.iter().enumerate().map(|(i, p)| self.row(Some(p), (i, selected), cx)))
            .when(projects.is_empty(), |list| {
                list.child(
                    div()
                        .id("folder-search-empty")
                        .role(Role::Status)
                        .aria_label("暂无文件夹")
                        .py_6()
                        .text_sm()
                        .text_center()
                        .child("暂无文件夹"),
                )
            });
        let header = h_flex()
            .h(rems(2.5))
            .flex_shrink_0()
            .items_center()
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(Icon::from(IconName::Search).size(rems(1.)).text_color(cx.theme().muted_foreground))
            .child(
                Input::new(&self.query).aria_label("搜索文件夹").appearance(false).bordered(false).flex_1(),
            );
        let footer = div().p_1().border_t_1().border_color(cx.theme().border).child(self.row(
            None,
            (projects.len(), selected),
            cx,
        ));
        v_flex()
            .id("composer-folder-popup")
            .w(rems(18.))
            .max_w(w.viewport_size().width - px(16.))
            .max_h(w.viewport_size().height - px(16.))
            .rounded(rems(1.))
            .overflow_hidden()
            .border_1()
            .border_color(cx.theme().border)
            .shadow_lg()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .on_key_down(cx.listener(Self::key))
            .child(header)
            .child(list)
            .child(footer)
    }
}
