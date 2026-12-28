use crate::workspace::Workspace;
use gpui_kit::component::{
    button::Button, button::ButtonVariants, h_flex, Icon, IconName, Sizable, TitleBar,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::sync::{Arc, OnceLock};

pub const PEN: &[u8] = include_bytes!("../assets/sidebar/SquarePen.svg");
pub const FOLDER_PLUS: &[u8] = include_bytes!("../assets/sidebar/FolderPlus.svg");
pub const TOOL_ICONS: [&[u8]; 4] = [
    include_bytes!("../assets/sidebar/CalendarClock.svg"),
    include_bytes!("../assets/sidebar/PackageCheck.svg"),
    include_bytes!("../assets/sidebar/LibraryBig.svg"),
    include_bytes!("../assets/sidebar/BookOpenText.svg"),
];

pub fn glyph(data: &[u8]) -> Icon {
    Icon::new(IconName::Square).data(data).small()
}

pub(crate) fn logo() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            #[cfg(target_os="windows")]
            return Arc::new(Image::from_bytes(ImageFormat::Png,crate::desktop_brand::png().to_vec()));
            #[cfg(not(target_os="windows"))]
            Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                include_bytes!("../../public/icon.svg").to_vec(),
            ))
        })
        .clone()
}

pub(crate) fn brand() -> &'static str {
    static TITLE: OnceLock<String> = OnceLock::new();
    TITLE.get_or_init(|| {
        format!(
            "{} v{}",
            {
                #[cfg(target_os="windows")]
                {crate::desktop_brand::name()}
                #[cfg(not(target_os="windows"))]
                {"原助理"}
            },
            crate::update_dialog::release::current_version()
        )
    })
}

impl Workspace {
    pub fn chrome(&self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let logo = crate::brand_icon::render(w, cx);
        let update = self.update_check.as_ref().map(|u| u.read(cx));
        let version = update.and_then(|u| u.badge());
        let update_label =
            version.map_or_else(|| crate::update_dialog::message("versionTitle").to_owned(),
                |v| crate::update_dialog::message("foundUpdate").replace("{version}", v));
        let narrow = crate::sidebar::narrow(w);
        let compact = w.viewport_size().width < px(680.).max(w.rem_size() * 40.);
        let icon_only = w.viewport_size().width < px(340.) + w.rem_size() * 8.;
        TitleBar::new().h(px(if narrow { 44. } else { 32. })).child(
            h_flex()
                .flex_1().min_w_0()
                .gap(px(if compact { 4. } else { 8. }))
                .when(narrow && !self.panes.secondary, |r| {
                    r.child(self.sidebar_toggle(self.home.drawer.is_none(), cx).occlude())
                })
                .child(
                    h_flex().id("title-version").min_w_0().gap_2()
                        .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new(brand()).build(w, cx))
                        .when(!compact || icon_only, |v| v.child(logo))
                        .when(!icon_only, |v| v.child(
                            div().min_w_0().max_w(rems(12.)).truncate()
                                .text_xs().font_weight(FontWeight::SEMIBOLD).child(brand()),
                        )),
                )
                .child(div().flex_1())
                .when(!self.panes.secondary, |bar| bar.child(self.chrome_status(compact, cx)))
                .child(
                    Button::new("aux-panel")
                        .occlude()
                        .ghost()
                        .small()
                        .flex_shrink_0().when(compact, |b| b.size(px(26.)))
                        .icon(IconName::PanelRight)
                        .tooltip("切换辅助面板")
                        .accessibility_label("切换辅助面板")
                        .on_click(cx.listener(|s, _, w, cx| s.toggle_aux(w, cx))),
                )
                .when(!self.panes.secondary && self.home.account.profile.logged_in, |bar| {
                    let title = crate::announcement::label("title");
                    bar.child(
                        Button::new("title-announcements")
                            .occlude()
                            .ghost()
                            .small()
                            .flex_shrink_0()
                            .size(px(if narrow { 32. } else { 24. }))
                            .icon(Icon::from(gpui_kit::assets::IconName::Megaphone).size(px(if narrow { 16. } else { 14. })))
                            .tooltip(title)
                            .accessibility_label(title)
                            .on_click(cx.listener(|s, _, w, cx| s.browse_announcements(w, cx))),
                    )
                })
                .when(iyw_claw_lib::brand::policy::visible("updates"), |bar| bar.child(
                    Button::new("title-update")
                        .occlude()
                        .ghost()
                        .small()
                        .flex_shrink_0()
                        .size(px(if narrow { 32. } else { 24. }))
                        .relative()
                        .when(update.is_some_and(|u| u.checking()), |b| {
                            b.child(crate::running_badge::spinner(
                                px(if narrow { 16. } else { 14. }),
                                crate::appearance::Colors::get(cx).muted_fg,
                                crate::running_badge::SESSION_PERIOD,
                            ))
                        })
                        .when(!update.is_some_and(|u| u.checking()), |b| {
                            b.icon(glyph(include_bytes!("../assets/sidebar/CircleArrowUp.svg"))
                                .size(px(if narrow { 16. } else { 14. })))
                        })
                        .tooltip(update_label.clone())
                        .accessibility_label(update_label)
                        .when(version.is_some(), |b| {
                            b.child(
                                div()
                                    .absolute()
                                    .top(px(2.))
                                    .right(px(2.))
                                    .size(px(6.))
                                    .rounded_full()
                                    .bg(crate::appearance::Colors::get(cx).danger())
                                    .shadow(vec![BoxShadow::new(px(0.),px(0.),crate::appearance::Colors::get(cx).background).spread_radius(px(1.))]),
                            )
                        })
                        .on_click(cx.listener(|s, _, w, cx| s.check_update_dialog(w, cx))),
                ))
                .when(
                    !crate::display_preferences::Display::browser_hidden(cx),
                    |bar| {
                        bar.child(
                            Button::new("browser")
                                .occlude()
                                .ghost()
                                .small()
                                .flex_shrink_0().when(compact, |b| b.size(px(26.)))
                                .icon(IconName::Globe)
                                .tooltip("内置浏览器")
                                .accessibility_label("内置浏览器")
                                .on_click(cx.listener(|s, _, w, cx| s.toggle_browser(w, cx))),
                        )
                    },
                )
                .child(
                    Button::new("search")
                        .occlude()
                        .ghost()
                        .small()
                        .flex_shrink_0().when(compact, |b| b.size(px(26.)))
                        .icon(IconName::Search)
                        .accessibility_label("搜索会话")
                        .tooltip("搜索会话")
                        .on_click(cx.listener(|s, _, w, cx| s.search_dialog(w, cx))),
                ),
        )
    }
}
