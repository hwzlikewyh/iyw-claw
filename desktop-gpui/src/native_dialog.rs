use crate::{motion::DialogLayout, workspace::Workspace};
use gpui_kit::base::{motion::Easing, Dialog, DialogPopup};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder;
use std::{
    rc::Rc,
    time::{Duration, Instant},
};

#[path="dialog_backdrop.rs"] mod backdrop;
use crate::motion::DIALOG_TIME as DURATION;
type Body = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type CanClose = Rc<dyn Fn(&App) -> bool>;

pub struct NativeDialog {
    owner: WeakEntity<Workspace>,
    pub scale: Rc<std::cell::Cell<f32>>,
    pub body: Body,
    pub can_close: CanClose,
    pub(crate) backdrop_closable: bool,
    layout: DialogLayout,
    title: &'static str,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
    opened: Option<Instant>,
    last_visibility: f32,
    backdrop: backdrop::Backdrop,
    leaving: Option<(Instant, f32, Duration)>,
    id: usize,
}

impl Workspace {
    pub fn open_native_dialog(
        &mut self,
        request: (DialogLayout, &'static str, Body, CanClose),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<NativeDialog> {
        let (layout, title, body, can_close) = request;
        let owner = cx.weak_entity();
        let focus = cx.focus_handle();
        let restore = window.focused(cx);
        let id = self.native_dialogs.len();
        let dialog = cx.new(|_| NativeDialog {
            owner,
            scale: Rc::new(std::cell::Cell::new(0.95)),
            body,
            can_close,
            backdrop_closable: true,
            layout,
            title,
            focus: focus.clone(),
            restore,
            opened: None,
            last_visibility: 0.,
            backdrop: Default::default(),
            leaving: None,
            id,
        });
        if !matches!(layout,DialogLayout::FileFullscreen) {
            backdrop::Backdrop::start(&dialog,window,cx);
        }
        dialog.update(cx,|_,cx|{cx.on_release(|s,cx|s.backdrop.release(cx)).detach();});
        self.native_dialogs.push(dialog.clone());
        self.dialog_count += 1;
        self.show_web_layers(false, cx);
        window.focus(&focus, cx);
        cx.notify();
        dialog
    }

    fn remove_native_dialog(&mut self, id: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.native_dialogs.iter().position(|d| d.entity_id() == id) else {
            return;
        };
        let dialog = self.native_dialogs.remove(index);
        if index == self.native_dialogs.len() {
            if let Some(focus) = dialog.read(cx).restore.clone() {
                window.focus(&focus, cx);
            }
        } else {
            let restore = dialog.read(cx).restore.clone();
            for (offset, layer) in self.native_dialogs[index..].iter().enumerate() {
                layer.update(cx, |state, cx| {
                    state.id = index + offset;
                    if offset == 0 { state.restore = restore.clone(); }
                    cx.notify();
                });
            }
        }
        self.dialog_count -= 1;
        if self.dialog_count == 0 {
            self.show_web_layers(true, cx);
        }
        cx.notify();
    }
}

impl NativeDialog {
    pub(crate) fn return_focus_to(&mut self, focus: FocusHandle) {
        self.restore = Some(focus);
    }

    pub(crate) fn set_title(&mut self, title: &'static str, cx: &mut Context<Self>) {
        self.title = title;
        cx.notify();
    }

    pub fn set_layout(&mut self, layout: DialogLayout, cx: &mut Context<Self>) {
        self.layout = layout;
        cx.notify();
    }

    pub(crate) fn replace_search(
        &mut self,
        body: Body,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_search() || self.is_closing() {
            return false;
        }
        self.layout = DialogLayout::Artifact;
        self.title = "成果预览";
        self.body = body;
        self.opened = None;
        self.last_visibility = 0.;
        w.focus(&self.focus, cx);
        cx.notify();
        true
    }

    pub fn is_search(&self) -> bool {
        matches!(self.layout, DialogLayout::Search)
    }
    pub fn is_login_gate(&self) -> bool {
        matches!(self.layout, DialogLayout::LoginGate) && !self.is_closing()
    }
    pub(crate) fn is_account_dialog(&self) -> bool {
        matches!(self.layout, DialogLayout::LoginGate | DialogLayout::Account) && !self.is_closing()
    }
    pub fn is_closing(&self) -> bool {
        self.leaving.is_some()
    }
    fn visibility(&mut self, now: Instant) -> f32 {
        let (start, from, to, duration) = match self.leaving {
            Some((start, from, duration)) => (start, from, 0., duration),
            None => (*self.opened.get_or_insert(now), 0., 1., DURATION),
        };
        if duration.is_zero() { return to; }
        let progress = now.duration_since(start).as_secs_f32() / duration.as_secs_f32();
        from + (to - from) * Easing::Ease.sample(progress.min(1.))
    }

    pub fn dismiss(dialog: &WeakEntity<Self>, window: &mut Window, cx: &mut App) {
        let dialog = dialog.clone();
        // 表单的点击处理先结束，再读取它的关闭条件。
        window.defer(cx, move |window, cx| {
            let _ = dialog.update(cx, |state, cx| state.leave(window, cx));
        });
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.leaving.is_some() || !(self.can_close)(cx) {
            return;
        }
        let owner = self.owner.clone();
        let id = cx.entity_id();
        let duration = if cx.reduce_motion() || !window.is_visible() {
            Duration::ZERO
        } else {
            DURATION.mul_f32(self.last_visibility)
        };
        self.leaving = Some((Instant::now(), self.last_visibility, duration));
        cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(duration).await;
            let _ = owner.update_in(cx, |s, w, cx| s.remove_native_dialog(id, w, cx));
        })
        .detach();
        cx.notify();
    }
}

impl Render for NativeDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::appearance::Colors::get(cx);
        let now = Instant::now();
        let waiting = !self.is_closing() && self.backdrop.waiting_for_pixels(window);
        let visibility = if waiting {
            0.
        } else if cx.reduce_motion() || !window.is_visible() {
            if self.is_closing() { 0. } else { 1. }
        } else {
            self.visibility(now)
        };
        self.last_visibility = visibility;
        let animating = if self.is_closing() { visibility > 0. } else { visibility < 1. };
        if animating && !waiting && !cx.reduce_motion() && window.is_visible() {
            window.request_animation_frame();
        }
        let scale = if matches!(self.layout, DialogLayout::Image | DialogLayout::FileFullscreen) {
            1.
        } else {
            0.95 + visibility * 0.05
        };
        self.scale.set(scale);
        let rem = f32::from(window.rem_size());
        let viewport = f32::from(window.viewport_size().width);
        let desired = match self.layout {
            DialogLayout::MarketDetail => 37.5 * rem,
            DialogLayout::MarketInstall => 36. * rem,
            DialogLayout::SkillInventory => 48. * rem,
            DialogLayout::WindowPicker => 64. * rem,
            DialogLayout::BotForm if viewport >= 640. => 32. * rem,
            DialogLayout::BotForm | DialogLayout::Standard => 28. * rem,
            _ => self.layout.width(viewport),
        };
        let width = desired
            .min((f32::from(window.viewport_size().width) - if matches!(self.layout,DialogLayout::FileFullscreen){0.}else{32.}).max(0.));
        let radius = match self.layout {
            DialogLayout::MarketDetail
            | DialogLayout::MarketInstall
            | DialogLayout::SkillInventory
            | DialogLayout::Project
            | DialogLayout::Knowledge
            | DialogLayout::Update
            | DialogLayout::Manager
            | DialogLayout::SessionDetails
            | DialogLayout::ProjectReference => 10.,
            DialogLayout::ConversationTools => crate::motion::CONVERSATION_TOOLS_RADIUS,
            DialogLayout::Artifact => crate::motion::ARTIFACT_RADIUS,
            DialogLayout::MemoryCorrection | DialogLayout::LibraryForm | DialogLayout::LibraryUpload | DialogLayout::LibraryPoints => 10.,
            DialogLayout::FileFullscreen => 0.,
            DialogLayout::Image => 8.,
            DialogLayout::Account
            | DialogLayout::LoginGate
            | DialogLayout::Logout
            | DialogLayout::SpaceSwitch
            | DialogLayout::Search => 18.,
            _ => 26.,
        };
        let shadow = vec![
            BoxShadow::new(
                px(0.),
                px(0.),
                if matches!(self.layout, DialogLayout::Image) {
                    white().opacity(0.1)
                } else {
                    colors.border
                },
            )
            .spread_radius(px(scale)),
            BoxShadow::new(px(0.), px(25. * scale), black().opacity(0.25))
                .blur_radius(px(50. * scale))
                .spread_radius(px(-12. * scale)),
        ];
        // 透明首帧也挂载内容，输入焦点和键盘导航不再等待后台截图。
        let body = (self.body)(window, cx);
        let surface = DialogPopup::new()
            .relative()
            .w(px(width * scale))
            .max_h(window.viewport_size().height - px(if matches!(self.layout,DialogLayout::FileFullscreen){0.}else{32.}))
            .rounded(px(radius * scale))
            .bg(if matches!(self.layout, DialogLayout::Image) {
                black().opacity(0.)
            } else {
                colors.background
            })
            .text_color(colors.foreground)
            .shadow(shadow)
            .opacity(visibility)
            .when(matches!(self.layout,DialogLayout::ConversationTools|DialogLayout::Artifact|DialogLayout::WindowPicker|DialogLayout::FileFullscreen),|s|s.overflow_hidden())
            .child(body);
        let weak = cx.weak_entity();
        let cancel = self.can_close.clone();
        let leaving = self.leaving.is_some();
        let dialog = Dialog::new(cx)
            .layer(self.id, true)
            .close_on_backdrop_press(self.backdrop_closable)
            .focus_handle(self.focus.clone())
            .accessibility_label(self.title)
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, _, cx| !leaving && cancel(cx))
            .on_close(move |_, w, cx| Self::dismiss(&weak, w, cx))
            .backdrop(self.backdrop.render((if matches!(self.layout,DialogLayout::Image){0.55}
                else if matches!(self.layout,DialogLayout::SpaceSwitch){if colors.dark{0.48}else{0.32}}
                else{0.8},visibility),window,cx))
            .popup(surface);
        if matches!(self.layout, DialogLayout::LoginGate) {
            dialog.child(crate::account::window_controls())
        } else {
            dialog
        }
    }
}
