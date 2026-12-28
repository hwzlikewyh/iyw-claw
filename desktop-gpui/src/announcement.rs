use crate::{
    motion::DialogLayout, native_dialog::NativeDialog, service::Service, workspace::Workspace,
};
use chrono::{DateTime, Local};
use gpui_kit::*;
use iyw_claw_lib::commands::announcement::{AnnouncementItem, AnnouncementState};
use serde_json::{json, Value};
use std::{
    cell::Cell,
    collections::{BTreeSet, VecDeque},
    rc::Rc,
    time::{Duration, Instant},
};

#[path = "announcement_content.rs"]
mod content;
#[path = "announcement_view.rs"]
mod view;
use content::Notice;

const POLL: Duration = Duration::from_secs(10 * 60);
const MAX_VISIBLE: usize = 3;
const LIST: &str = "iyw_announcements_list";

pub(crate) fn label(key: &str) -> &'static str {
    crate::native_language::active_catalog()["Announcement"][key]
        .as_str()
        .unwrap_or_default()
}

pub(crate) struct AccountChanged;
impl EventEmitter<AccountChanged> for Workspace {}

#[derive(Default)]
pub(crate) struct Announcements {
    checked: Option<Instant>,
    dialog: Option<WeakEntity<NativeDialog>>,
    pending: VecDeque<Notice>,
    more: bool,
    saving: bool,
}

fn pending(items: Vec<AnnouncementItem>, state: AnnouncementState) -> (VecDeque<Notice>, bool) {
    let now = Local::now();
    let today = now.format("%Y-%m-%d").to_string();
    let mut rows = items.into_iter().filter(|item| {
        !state.read.contains_key(&item.id)
            && state.dismissed.get(&item.id) != Some(&today)
            && !DateTime::parse_from_rfc3339(&item.publish_at).is_ok_and(|at| at > now)
            && !item
                .expire_at
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .is_some_and(|at| at <= now)
    });
    let visible = rows.by_ref().take(MAX_VISIBLE).map(Notice::from).collect();
    (visible, rows.next().is_some())
}

impl Workspace {
    pub(crate) fn reset_announcements(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let state = std::mem::take(&mut self.home.account.announcements);
        if let Some(modal) = state.dialog {
            NativeDialog::dismiss(&modal, w, cx);
        }
    }

    fn announcements_ready(&self) -> bool {
        let account = &self.home.account;
        self.visible
            && !self.panes.secondary
            && self.dialog_count == 0
            && account.profile.logged_in
            && account.announcements.dialog.is_none()
            && !account.announcements.saving
    }

    pub(crate) fn check_announcements(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.announcements_ready() {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let feed = &mut self.home.account.announcements;
        if let Some(notice) = feed.pending.pop_front() {
            let count = feed.pending.len() + 1;
            return self.present_announcements((api, Some((notice, count))), w, cx);
        }
        if feed.checked.is_some_and(|at| at.elapsed() < POLL) {
            return;
        }
        let ticket = Instant::now();
        let account = self.controls.epoch;
        feed.checked = Some(ticket);
        let query = cx.background_executor().spawn(async move {
            let rows = api.call::<Vec<AnnouncementItem>>(LIST, json!({}))?;
            let state = api.call("iyw_announcements_state_get", json!({}))?;
            Ok::<_, String>(pending(rows, state))
        });
        cx.spawn_in(w, async move |owner, cx| {
            let Ok((pending, more)) = query.await else {
                return;
            };
            let _ = owner.update_in(cx, |s, w, cx| {
                let feed = &mut s.home.account.announcements;
                if account != s.controls.epoch || feed.checked != Some(ticket) {
                    return;
                }
                if !s.visible {
                    feed.checked = None;
                    return;
                }
                feed.pending = pending;
                feed.more = more;
                s.check_announcements(w, cx);
            });
        })
        .detach();
    }

    pub(crate) fn browse_announcements(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.announcements_ready() {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.home.account.announcements = Default::default();
        self.present_announcements((api, None), w, cx);
    }

    fn present_announcements(
        &mut self,
        (api, alert): (Service, Option<(Notice, usize)>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = cx.weak_entity();
        let account = self.controls.epoch;
        let panel = cx.new(|_| Panel {
            api,
            alert,
            items: None,
            viewed: BTreeSet::new(),
            modal: None,
            expanded: BTreeSet::new(),
            dismiss_today: false,
            scale: Rc::new(Cell::new(1.)),
        });
        let body = panel.clone();
        let modal = self.open_native_dialog(
            (
                DialogLayout::Standard,
                label("title"),
                Rc::new(move |_, _| body.clone().into_any_element()),
                Rc::new(|_| true),
            ),
            w,
            cx,
        );
        self.home.account.announcements.dialog = Some(modal.downgrade());
        panel.update(cx, |s, cx| {
            s.scale = modal.read(cx).scale.clone();
            s.modal = Some(modal.downgrade());
            if s.alert.is_none() {
                s.reload(cx);
            }
            cx.on_release_in(w, move |panel, w, cx| {
                let action = panel.action();
                w.defer(cx, move |w, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if s.controls.epoch == account {
                            s.finish_announcement(action, w, cx);
                        }
                    });
                });
            })
            .detach();
        });
    }

    fn finish_announcement(
        &mut self,
        action: Option<(&'static str, Value)>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let feed = &mut self.home.account.announcements;
        feed.dialog = None;
        let Some((command, data)) = action else {
            return self.check_announcements(w, cx);
        };
        let Some(api) = self.api.clone() else { return };
        let account = self.controls.epoch;
        feed.saving = true;
        let save = api.read_async::<Value>(cx.background_executor(), command, data);
        cx.spawn_in(w, async move |owner, cx| {
            let saved = save.await.is_ok();
            let _ = owner.update_in(cx, |s, w, cx| {
                if account != s.controls.epoch {
                    return;
                }
                let feed = &mut s.home.account.announcements;
                feed.saving = false;
                if !saved {
                    eprintln!("公告状态保存失败，稍后重新核对");
                    feed.more = false;
                    feed.checked = Some(Instant::now());
                } else if feed.pending.is_empty() && feed.more {
                    feed.checked = None;
                }
                s.check_announcements(w, cx);
            });
        })
        .detach();
    }
}

struct Panel {
    api: Service,
    modal: Option<WeakEntity<NativeDialog>>,
    scale: Rc<Cell<f32>>,
    alert: Option<(Notice, usize)>,
    dismiss_today: bool,
    items: Option<Result<Vec<Notice>, String>>,
    expanded: BTreeSet<usize>,
    viewed: BTreeSet<String>,
}

impl Panel {
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.items = None;
        let api = self.api.clone();
        let query = cx.background_executor().spawn(async move {
            api.call::<Vec<AnnouncementItem>>(LIST, json!({}))
                .map(|list| list.into_iter().map(Notice::from).collect())
        });
        cx.spawn(async move |panel, cx| {
            let result = query.await;
            let _ = panel.update(cx, |s, cx| {
                s.items = Some(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn action(&mut self) -> Option<(&'static str, Value)> {
        if let Some((item, _)) = &self.alert {
            if self.dismiss_today {
                return Some(("iyw_announcements_dismiss_today", json!({"id":item.id})));
            }
            self.viewed.insert(item.id.clone());
        }
        (!self.viewed.is_empty())
            .then(|| ("iyw_announcements_mark_read", json!({"ids":self.viewed})))
    }
}
