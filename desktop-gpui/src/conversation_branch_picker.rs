use crate::{
    service::{Project, Service},
    workspace::Workspace,
};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{
        button::{Button as Trigger, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState},
        popover::{Popover, PopoverState},
        v_flex, ActiveTheme, Disableable, Icon, Sizable,
    },
    prelude::FluentBuilder,
    *,
};
use serde_json::json;
use std::collections::BTreeSet;

#[path = "conversation_branch_switch.rs"]
mod switching;
#[path = "conversation_branch_tree.rs"]
mod tree;
use tree::{Action, Branches, Row};

struct Picker {
    owner: WeakEntity<Workspace>,
    api: Service,
    folder: Project,
    current: Option<String>,
    query: Entity<InputState>,
    popup: Option<WeakEntity<PopoverState>>,
    branches: Option<Result<Branches, String>>,
    open: BTreeSet<String>,
    active: usize,
    scroll: ScrollHandle,
    revision: u64,
}

pub(super) fn picker(
    (folder, api, epoch, disabled): (&Project, Service, u64, bool),
    w: &mut Window,
    cx: &mut Context<Workspace>,
) -> Option<AnyElement> {
    let owner = cx.weak_entity();
    let folder = folder.clone();
    let key: SharedString = format!("branch-picker:{}:{:?}:{epoch}", folder.id, folder.git_branch).into();
    let panel = w.use_keyed_state(key.clone(), cx, move |w, cx| Picker::new((owner, api, folder), w, cx));
    let current = panel.read(cx).current.clone()?;
    let focus = panel.read(cx).query.focus_handle(cx);
    let title = format!("Git 分支：{current}");
    let trigger = Trigger::new("conversation-branch")
        .ghost()
        .xsmall()
        .h(rems(1.5))
        .px(rems(0.375))
        .gap(rems(0.125))
        .min_w_0()
        .rounded_full()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .disabled(disabled)
        .accessibility_label(title.clone())
        .tooltip(title)
        .child(Icon::from(IconName::GitBranch).size(rems(0.75)))
        .child(div().max_w(px(160.)).truncate().child(current))
        .child(Icon::from(IconName::ChevronDown).size(rems(0.75)));
    let toggled = panel.clone();
    Some(
        Popover::new((ElementId::from(key), "popup"))
            .anchor(Anchor::BottomLeft)
            .track_focus(&focus)
            .appearance(false)
            .p_0()
            .trigger(trigger)
            .on_open_change(move |open, w, cx| {
                toggled.update(cx, |s, cx| {
                    s.revision += 1;
                    if *open {
                        s.reset(w, cx);
                        s.load(true, cx);
                    }
                })
            })
            .content(move |_, _, cx| {
                let popup = cx.weak_entity();
                panel.update(cx, |s, _| s.popup = Some(popup));
                panel.clone()
            })
            .into_any_element(),
    )
}

impl Picker {
    fn new(
        (owner, api, folder): (WeakEntity<Workspace>, Service, Project),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder("搜索分支..."));
        cx.subscribe(&query, |s: &mut Self, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                s.active = 0;
                s.scroll.scroll_to_item(0);
                cx.notify();
            }
        })
        .detach();
        let s = Self {
            current: folder.git_branch.clone(),
            owner,
            api,
            folder,
            query,
            popup: None,
            branches: None,
            open: BTreeSet::new(),
            active: 0,
            scroll: ScrollHandle::new(),
            revision: 0,
        };
        s.load(false, cx);
        s
    }
    fn reset(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |q, cx| {
            q.set_value("", w, cx);
            q.focus(w, cx)
        });
        self.branches = None;
        self.active = 0;
        self.open.clear();
        self.scroll.scroll_to_item(0);
    }
    fn load(&self, list: bool, cx: &mut Context<Self>) {
        let (api, path, rev) = (self.api.clone(), self.folder.path.clone(), self.revision);
        cx.spawn(async move |panel, cx| {
            let (branch, rows) = cx
                .background_executor()
                .spawn(async move {
                    let branch = api.call::<Option<String>>("get_git_branch", json!({"path":path}));
                    let rows =
                        list.then(|| api.call::<Branches>("git_list_all_branches", json!({"path":path})));
                    (branch, rows)
                })
                .await;
            let _ = panel.update(cx, |s, cx| {
                if s.revision != rev {
                    return;
                }
                if let Ok(current) = branch {
                    s.current = current;
                }
                if let Some(name) = &s.current {
                    for (offset, _) in name.match_indices('/') {
                        s.open.insert(format!("local/{}", &name[..offset]));
                    }
                }
                s.branches = rows;
                let _ = s.owner.update(cx, |_, cx| cx.notify());
                cx.notify();
            });
        })
        .detach();
    }
    fn activate(&mut self, action: Action, w: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::Group(key) => {
                if !self.open.remove(&key) {
                    self.open.insert(key);
                }
                cx.notify();
            }
            Action::Branch { name, remote } => {
                let local =
                    if remote { name.split_once('/').map_or(name.as_str(), |(_, b)| b) } else { &name };
                let target = (self.current.as_deref() != Some(local)).then(|| self.folder.clone());
                let popup = self.popup.clone();
                let owner = self.owner.clone();
                // dismiss 会同步回调此选择器，等当前事件释放它后再关闭。
                w.defer(cx, move |w, cx| {
                    if let Some(popup) = popup {
                        let _ = popup.update(cx, |p, cx| p.dismiss(w, cx));
                    }
                    if let Some(folder) = target {
                        let _ = owner.update(cx, |s, cx| s.select_branch(folder, (name, remote), w, cx));
                    }
                });
            }
        }
    }
    fn rows(&self, cx: &App) -> Vec<Row> {
        self.branches
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map(|b| b.rows(&self.query.read(cx).value(), &self.open))
            .unwrap_or_default()
    }
    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if !matches!(key, "up" | "down" | "enter")
            || self.query.update(cx, |q, cx| q.marked_text_range(w, cx).is_some())
        {
            return;
        }
        let actions: Vec<_> =
            self.rows(cx).into_iter().enumerate().filter(|(_, r)| r.action.is_some()).collect();
        if actions.is_empty() {
            return;
        }
        let pos = actions.iter().position(|(i, _)| *i == self.active).unwrap_or(0);
        let next = match key {
            "up" => pos.saturating_sub(1),
            "down" => (pos + 1).min(actions.len() - 1),
            _ => {
                self.activate(actions[pos].1.action.clone().unwrap(), w, cx);
                cx.stop_propagation();
                return;
            }
        };
        self.active = actions[next].0;
        self.scroll.scroll_to_item(self.active);
        cx.stop_propagation();
        cx.notify();
    }
}

#[path = "conversation_branch_view.rs"]
mod view;
